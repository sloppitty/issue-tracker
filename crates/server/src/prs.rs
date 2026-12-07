//! Talks to GitHub: closes items once their linked PRs merge, and keeps each project's
//! version in step with its repo's latest release, marking what each new release shipped.
//!
//! Keeps its request count low: answers are revalidated with ETags (a 304 is free against the
//! rate limit when authenticated), merged PRs are remembered and never asked about again, and
//! once GitHub says the limit is spent every call is skipped until it resets.

use crate::AppState;
use reqwest::{header, StatusCode};
use serde_json::Value;
use shared::{default_next_version, is_closed, is_newer_version, parse_github_pr};
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use tokio::sync::Notify;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub struct GitHub {
    http: reqwest::Client,
    cfg: Mutex<GitHubConfig>,
    /// Wakes the poll loop so new intervals take effect without waiting out the old ones.
    reconfigured: Notify,
    /// Path -> (ETag, the one field we read from the last 200 response).
    etags: Mutex<HashMap<String, (String, Value)>>,
    /// PR URLs known to be merged. Merging can't be undone, so these are never fetched again.
    merged: Mutex<HashSet<String>>,
    /// Set when GitHub reports the rate limit spent; no requests go out before it.
    paused_until: Mutex<Option<Instant>>,
    /// (remaining, limit) from the last response's rate-limit headers.
    rate: Mutex<Option<(u64, u64)>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GitHubConfig {
    pub token: Option<String>,
    /// How often open items' PRs are checked.
    pub interval: Duration,
    /// How often release tags are synced. Releases change rarely, so this is much slower.
    pub release_interval: Duration,
}

/// Floors that keep a typo from hammering the API.
pub const MIN_PR_POLL_SECS: u64 = 60;
pub const MIN_RELEASE_POLL_SECS: u64 = 300;

fn clamp(mut cfg: GitHubConfig) -> GitHubConfig {
    cfg.token = cfg.token.map(|t| t.trim().to_string()).filter(|t| !t.is_empty());
    cfg.interval = cfg.interval.max(Duration::from_secs(MIN_PR_POLL_SECS));
    cfg.release_interval = cfg.release_interval.max(Duration::from_secs(MIN_RELEASE_POLL_SECS));
    cfg
}

enum Fetch {
    Found(Value),
    NotFound,
    Failed,
}

impl GitHub {
    pub fn new(cfg: GitHubConfig) -> Self {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(20))
            .user_agent("trk-server")
            .build()
            .expect("build http client");
        Self {
            http,
            cfg: Mutex::new(clamp(cfg)),
            reconfigured: Notify::new(),
            etags: Mutex::default(),
            merged: Mutex::default(),
            paused_until: Mutex::default(),
            rate: Mutex::default(),
        }
    }

    pub fn config(&self) -> GitHubConfig {
        self.cfg.lock().unwrap().clone()
    }

    /// Applies new settings. A changed token gets a fresh rate-limit budget, so the pause is lifted.
    pub fn set(&self, cfg: GitHubConfig) {
        let cfg = clamp(cfg);
        let mut cur = self.cfg.lock().unwrap();
        if *cur == cfg {
            return;
        }
        if cur.token != cfg.token {
            *self.paused_until.lock().unwrap() = None;
            *self.rate.lock().unwrap() = None;
        }
        *cur = cfg;
        self.reconfigured.notify_one();
    }

    pub fn has_token(&self) -> bool {
        self.cfg.lock().unwrap().token.is_some()
    }

    /// (remaining, limit) as of the last GitHub response, if any went out yet.
    pub fn rate(&self) -> Option<(u64, u64)> {
        *self.rate.lock().unwrap()
    }

    /// GETs `path` and returns `field` of the JSON body, revalidating a cached copy when we have one.
    async fn fetch(&self, path: &str, field: &str) -> Fetch {
        if self.paused_until.lock().unwrap().is_some_and(|t| Instant::now() < t) {
            return Fetch::Failed;
        }
        let cached = self.etags.lock().unwrap().get(path).cloned();
        let mut req = self
            .http
            .get(format!("https://api.github.com/{path}"))
            .header(header::ACCEPT, "application/vnd.github+json");
        if let Some(t) = self.config().token {
            req = req.bearer_auth(t);
        }
        if let Some((etag, _)) = &cached {
            req = req.header(header::IF_NONE_MATCH, etag);
        }
        let res = match req.send().await {
            Ok(r) => r,
            Err(e) => {
                eprintln!("GitHub {path} failed: {e}");
                return Fetch::Failed;
            }
        };
        let header_num = |k: &str| res.headers().get(k)?.to_str().ok()?.parse::<u64>().ok();
        if let (Some(left), Some(limit)) = (header_num("x-ratelimit-remaining"), header_num("x-ratelimit-limit")) {
            *self.rate.lock().unwrap() = Some((left, limit));
        }
        match res.status() {
            StatusCode::NOT_MODIFIED => cached.map_or(Fetch::Failed, |(_, v)| Fetch::Found(v)),
            StatusCode::NOT_FOUND => Fetch::NotFound,
            s if s.is_success() => {
                let etag = res.headers().get(header::ETAG).and_then(|v| v.to_str().ok()).map(String::from);
                let Ok(body) = res.json::<Value>().await else { return Fetch::Failed };
                let v = body.get(field).cloned().unwrap_or(Value::Null);
                if let Some(etag) = etag {
                    self.etags.lock().unwrap().insert(path.to_string(), (etag, v.clone()));
                }
                Fetch::Found(v)
            }
            s => {
                if let Some(wait) = rate_limit_wait(s, res.headers()) {
                    *self.paused_until.lock().unwrap() = Some(Instant::now() + wait);
                    let hint = if self.has_token() { "" } else { " (no GitHub token set: limit is 60/hour)" };
                    eprintln!("GitHub rate limit hit{hint}; pausing checks for {}s", wait.as_secs());
                } else {
                    // GitHub's message says why, e.g. a token that isn't allowed on this repo or org.
                    let msg = res.json::<Value>().await.ok().and_then(|b| b["message"].as_str().map(String::from));
                    eprintln!("GitHub {path} failed: HTTP {s}{}", msg.map(|m| format!(": {m}")).unwrap_or_default());
                }
                Fetch::Failed
            }
        }
    }

    /// Tag of the repo's latest published release. `None` if it has none or GitHub couldn't be reached.
    async fn latest_release(&self, owner_repo: &str) -> Option<String> {
        match self.fetch(&format!("repos/{owner_repo}/releases/latest"), "tag_name").await {
            Fetch::Found(Value::String(tag)) => Some(tag),
            // No releases yet, or a private repo the token can't see: the version stays hand-set.
            Fetch::NotFound => None,
            _ => {
                // Without this the version silently stays behind GitHub.
                eprintln!("release sync {owner_repo}: couldn't read the latest release; version left as is");
                None
            }
        }
    }

    /// `Some(true)` merged, `Some(false)` not merged (yet), `None` couldn't tell.
    async fn merged(&self, url: &str) -> Option<bool> {
        if self.merged.lock().unwrap().contains(url) {
            return Some(true);
        }
        let (owner, repo, n) = parse_github_pr(url)?;
        let path = format!("repos/{owner}/{repo}/pulls/{n}");
        match self.fetch(&path, "merged").await {
            Fetch::Found(Value::Bool(true)) => {
                self.merged.lock().unwrap().insert(url.to_string());
                self.etags.lock().unwrap().remove(&path);
                Some(true)
            }
            Fetch::Found(Value::Bool(false)) => Some(false),
            Fetch::NotFound => {
                eprintln!("PR check {url} failed: not found");
                None
            }
            _ => None,
        }
    }
}

/// How long to back off if `status` + headers say a rate limit was hit, primary or secondary.
fn rate_limit_wait(status: StatusCode, h: &header::HeaderMap) -> Option<Duration> {
    if status != StatusCode::FORBIDDEN && status != StatusCode::TOO_MANY_REQUESTS {
        return None;
    }
    let num = |k: &str| h.get(k).and_then(|v| v.to_str().ok()).and_then(|v| v.parse::<u64>().ok());
    if let Some(secs) = num("retry-after") {
        return Some(Duration::from_secs(secs.max(1)));
    }
    if num("x-ratelimit-remaining") == Some(0) {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let reset = num("x-ratelimit-reset").unwrap_or(now + 60);
        return Some(Duration::from_secs(reset.saturating_sub(now).max(1)));
    }
    // A secondary limit without hints: GitHub asks clients to wait at least a minute.
    (status == StatusCode::TOO_MANY_REQUESTS).then(|| Duration::from_secs(60))
}

/// Runs forever: checks open items with PR links every `interval`, syncs project versions
/// every `release_interval`. Both run once at startup; interval changes apply right away.
pub async fn run(st: AppState) {
    use tokio::time::{sleep_until, Instant};
    let (mut last_prs, mut last_releases): (Option<Instant>, Option<Instant>) = (None, None);
    let due = |last: Option<Instant>, every: Duration| last.map_or_else(Instant::now, |t| t + every);
    let mut shutdown = st.shutdown.clone();
    loop {
        let cfg = st.github.config();
        tokio::select! {
            _ = sleep_until(due(last_prs, cfg.interval)) => {
                check(&st, None).await;
                last_prs = Some(Instant::now());
            }
            _ = sleep_until(due(last_releases, cfg.release_interval)) => {
                sync_versions(&st, None).await;
                last_releases = Some(Instant::now());
            }
            _ = st.github.reconfigured.notified() => {}
            _ = shutdown.changed() => return,
        }
    }
}

/// Checks one item, or all open items with PR links, closing those whose PRs all merged.
pub async fn check(st: &AppState, only: Option<i64>) {
    let rows: Vec<(i64, String, String, Vec<String>)> = match sqlx::query_as(
        "SELECT id, project_slug, status, pr_urls FROM items
         WHERE cardinality(pr_urls) > 0 AND status NOT IN ('done', 'discarded')
           AND ($1::bigint IS NULL OR id = $1)",
    )
    .bind(only)
    .fetch_all(&st.db)
    .await
    {
        Ok(r) => r,
        Err(e) => return eprintln!("PR watcher query failed: {e}"),
    };
    for (id, slug, status, urls) in rows {
        let mut all_merged = true;
        for u in &urls {
            if st.github.merged(u).await != Some(true) {
                all_merged = false;
                break;
            }
        }
        if !all_merged || is_closed(&status) {
            continue;
        }
        if let Err(e) = close(st, id, &status, &urls).await {
            eprintln!("closing #{id} after merge failed: {e}");
            continue;
        }
        st.notify(&slug);
        crate::api::schedule_refresh(st, &slug).await;
    }
}

async fn close(st: &AppState, id: i64, old: &str, urls: &[String]) -> sqlx::Result<()> {
    let mut tx = st.db.begin().await?;
    // Re-check under the lock: someone may have closed it while we were asking GitHub.
    let res = sqlx::query(
        "UPDATE items SET status = 'done', updated_at = now()
         WHERE id = $1 AND status NOT IN ('done', 'discarded')",
    )
    .bind(id)
    .execute(&mut *tx)
    .await?;
    if res.rows_affected() == 0 {
        return Ok(());
    }
    let what = if urls.len() == 1 { "PR merged".to_string() } else { format!("all {} PRs merged", urls.len()) };
    for body in [format!("status {old} -> done"), format!("{what}: {}", urls.join(" "))] {
        sqlx::query("INSERT INTO events (item_id, actor, machine, body) VALUES ($1, 'github', 'server', $2)")
            .bind(id)
            .bind(body)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await
}

/// Sets each GitHub-hosted project's version (one project, or all) to its latest release tag.
/// Projects without releases, or on other hosts, keep the version set by hand.
pub async fn sync_versions(st: &AppState, only: Option<&str>) {
    let rows: Vec<(String, String, String, String)> = match sqlx::query_as(
        "SELECT slug, repo, version, next_version FROM projects
         WHERE repo LIKE 'github.com/%' AND ($1::text IS NULL OR slug = $1)",
    )
    .bind(only)
    .fetch_all(&st.db)
    .await
    {
        Ok(r) => r,
        Err(e) => return eprintln!("version sync query failed: {e}"),
    };
    for (slug, repo, version, next) in rows {
        let Some(tag) = st.github.latest_release(repo.trim_start_matches("github.com/")).await else {
            continue;
        };
        // Only move forward: `trk release` may have set the version before GitHub publishes it.
        if !is_newer_version(&tag, &version) {
            continue;
        }
        // A new release ships everything on main.
        if let Err(e) = crate::api::record_release(&st.db, &slug, &tag, "github", "server", "").await {
            eprintln!("recording release {tag} for {slug} failed: {e}");
            continue;
        }
        let next = default_next_version(&tag, Some(&next)).unwrap_or(next);
        let res = sqlx::query("UPDATE projects SET version = $2, next_version = $3, updated_at = now() WHERE slug = $1")
            .bind(&slug)
            .bind(&tag)
            .bind(next)
            .execute(&st.db)
            .await;
        if let Err(e) = res {
            eprintln!("version sync {slug} failed: {e}");
            continue;
        }
        st.notify(&slug);
        crate::api::schedule_refresh(st, &slug).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(pairs: &[(&'static str, &str)]) -> header::HeaderMap {
        pairs.iter().map(|(k, v)| (header::HeaderName::from_static(k), v.parse().unwrap())).collect()
    }

    #[test]
    fn backs_off_only_on_rate_limits() {
        let none = headers(&[]);
        assert_eq!(rate_limit_wait(StatusCode::INTERNAL_SERVER_ERROR, &none), None);
        // A plain 403 (e.g. no access to a private repo) is not a rate limit.
        assert_eq!(rate_limit_wait(StatusCode::FORBIDDEN, &headers(&[("x-ratelimit-remaining", "12")])), None);
        assert_eq!(rate_limit_wait(StatusCode::FORBIDDEN, &headers(&[("retry-after", "30")])), Some(Duration::from_secs(30)));
        assert_eq!(rate_limit_wait(StatusCode::TOO_MANY_REQUESTS, &none), Some(Duration::from_secs(60)));
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
        let reset = (now + 600).to_string();
        let wait = rate_limit_wait(
            StatusCode::FORBIDDEN,
            &headers(&[("x-ratelimit-remaining", "0"), ("x-ratelimit-reset", &reset)]),
        )
        .unwrap();
        assert!((598..=600).contains(&wait.as_secs()));
    }
}
