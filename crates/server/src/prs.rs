//! Talks to GitHub: closes items once their linked PRs merge, and keeps each project's
//! version in step with its repo's latest release, marking what each new release shipped.
//!
//! Keeps its request count low:
//! - Multiple watched PRs in the same repo are checked with a single `pulls?state=closed` request
//!   instead of one request per PR, and open-PR commits/comments don't churn its ETag.
//! - Answers are revalidated with ETags (304 is free against the rate limit when authenticated).
//! - Merged PRs are remembered forever; 404/403 targets back off exponentially; 401, 5xx/network
//!   errors, and exhausted quotas pause globally. Changing the token clears all backoffs and
//!   triggers an immediate re-check.

use crate::AppState;
use reqwest::{header, StatusCode};
use serde::Deserialize;
use serde_json::Value;
use shared::{default_next_version, is_closed, is_newer_version, parse_github_pr};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::sync::Notify;

const GITHUB_API_BASE: &str = "https://api.github.com";

/// Floors that keep a typo from hammering the API.
pub const MIN_PR_POLL_SECS: u64 = 60;
pub const MIN_RELEASE_POLL_SECS: u64 = 300;

const PR_BACKOFF_BASE: Duration = Duration::from_secs(15 * 60);
const RELEASE_BACKOFF_BASE: Duration = Duration::from_secs(60 * 60);
const MAX_BACKOFF: Duration = Duration::from_secs(6 * 60 * 60);
const TRANSIENT_BACKOFF_BASE: Duration = Duration::from_secs(60);
const MAX_TRANSIENT_BACKOFF: Duration = Duration::from_secs(30 * 60);
const UNAUTHORIZED_PAUSE: Duration = Duration::from_secs(60 * 60);
const CLOSED_PULLS_PAGE_SIZE: usize = 100;

pub struct GitHub {
    http: reqwest::Client,
    api_base: String,
    cfg: Mutex<GitHubConfig>,
    /// Wakes the poll loop so new intervals or tokens take effect without waiting out old timers.
    reconfigured: Notify,
    state: Mutex<PollState>,
}

#[derive(Default)]
struct PollState {
    /// Path -> (ETag, parsed value from the last 200 response).
    etags: HashMap<String, (String, Cached)>,
    /// PR URLs known to be merged. Merging can't be undone, so these are never fetched again.
    merged: HashSet<String>,
    /// PR URLs verified unmerged; skips per-PR fallback on repos with >= 100 closed PRs because
    /// a future merge updates `updated_at` and puts the PR at the top of `pulls?state=closed`.
    seen_unmerged: HashSet<String>,
    /// Per-target exponential backoff for 404/403 (private repo, missing PR, no releases yet).
    backoffs: HashMap<String, Backoff>,
    /// Global pause: rate limit spent, 401 bad token, or transient 5xx/network backoff.
    paused_until: Option<Instant>,
    /// Consecutive transient errors (network / 5xx) for global exponential backoff.
    transient_failures: u32,
    /// (remaining, limit) from the last response's rate-limit headers.
    rate: Option<(u64, u64)>,
    /// Incremented whenever the token changes so `run()` triggers an immediate re-check.
    token_gen: u64,
}

struct Backoff {
    until: Instant,
    failures: u32,
}

#[derive(Clone)]
enum Cached {
    Tag(Option<String>),
    Merged(bool),
    ClosedPulls {
        merged: HashSet<u64>,
        closed_unmerged: HashSet<u64>,
        truncated: bool,
    },
}

#[derive(Deserialize)]
struct PullSummary {
    number: u64,
    merged_at: Option<Value>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GitHubConfig {
    pub token: Option<String>,
    /// How often open items' PRs are checked.
    pub interval: Duration,
    /// How often release tags are synced. Releases change rarely, so this is much slower.
    pub release_interval: Duration,
}

fn clamp(mut cfg: GitHubConfig) -> GitHubConfig {
    cfg.token = cfg.token.map(|t| t.trim().to_string()).filter(|t| !t.is_empty());
    cfg.interval = cfg.interval.max(Duration::from_secs(MIN_PR_POLL_SECS));
    cfg.release_interval = cfg.release_interval.max(Duration::from_secs(MIN_RELEASE_POLL_SECS));
    cfg
}

fn backoff_delay(base: Duration, max: Duration, failures: u32) -> Duration {
    let shift = failures.saturating_sub(1).min(16);
    base.saturating_mul(1u32 << shift).min(max)
}

enum Fetch {
    Found(Cached),
    NotFound,
    Forbidden,
    Failed,
}

impl GitHub {
    pub fn new(cfg: GitHubConfig) -> Self {
        Self::new_with_base(cfg, GITHUB_API_BASE)
    }

    fn new_with_base(cfg: GitHubConfig, api_base: impl Into<String>) -> Self {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(20))
            .user_agent("trk-server")
            .build()
            .expect("build http client");
        Self {
            http,
            api_base: api_base.into().trim_end_matches('/').to_string(),
            cfg: Mutex::new(clamp(cfg)),
            reconfigured: Notify::new(),
            state: Mutex::default(),
        }
    }

    pub fn config(&self) -> GitHubConfig {
        self.cfg.lock().unwrap().clone()
    }

    /// Applies new settings. A changed token clears caches, rate-limit pauses, and error backoffs,
    /// and wakes the poll loop for an immediate re-check.
    pub fn set(&self, cfg: GitHubConfig) {
        let cfg = clamp(cfg);
        let token_changed = {
            let mut cur = self.cfg.lock().unwrap();
            if *cur == cfg {
                return;
            }
            let changed = cur.token != cfg.token;
            *cur = cfg;
            changed
        };
        if token_changed {
            let mut st = self.state.lock().unwrap();
            st.etags.clear();
            st.seen_unmerged.clear();
            st.backoffs.clear();
            st.paused_until = None;
            st.transient_failures = 0;
            st.rate = None;
            st.token_gen += 1;
        }
        self.reconfigured.notify_one();
    }

    pub fn has_token(&self) -> bool {
        self.cfg.lock().unwrap().token.is_some()
    }

    /// (remaining, limit) as of the last GitHub response, if any went out yet.
    pub fn rate(&self) -> Option<(u64, u64)> {
        self.state.lock().unwrap().rate
    }

    fn token_gen(&self) -> u64 {
        self.state.lock().unwrap().token_gen
    }

    fn is_paused(&self) -> bool {
        self.state.lock().unwrap().paused_until.is_some_and(|t| Instant::now() < t)
    }

    fn is_backed_off(&self, key: &str) -> bool {
        self.state.lock().unwrap().backoffs.get(key).is_some_and(|b| Instant::now() < b.until)
    }

    fn clear_backoff(&self, key: &str) {
        self.state.lock().unwrap().backoffs.remove(key);
    }

    /// Records a per-target failure and returns `(failures, wait)` so callers can log once.
    fn record_backoff(&self, key: &str, min_base: Duration, interval: Duration) -> (u32, Duration) {
        let base = min_base.max(interval.saturating_mul(2)).min(MAX_BACKOFF);
        let mut st = self.state.lock().unwrap();
        let entry = st.backoffs.entry(key.to_string()).or_insert(Backoff { until: Instant::now(), failures: 0 });
        entry.failures = entry.failures.saturating_add(1);
        let wait = backoff_delay(base, MAX_BACKOFF, entry.failures);
        entry.until = Instant::now() + wait;
        (entry.failures, wait)
    }

    fn pause_transient(&self, gen: u64, reason: &str) {
        let wait = {
            let mut st = self.state.lock().unwrap();
            if st.token_gen != gen {
                return;
            }
            st.transient_failures = st.transient_failures.saturating_add(1);
            let wait = backoff_delay(TRANSIENT_BACKOFF_BASE, MAX_TRANSIENT_BACKOFF, st.transient_failures);
            st.paused_until = Some(Instant::now() + wait);
            wait
        };
        eprintln!("{reason}; pausing GitHub checks for {}s", wait.as_secs());
    }

    fn is_merged(&self, url: &str) -> bool {
        self.state.lock().unwrap().merged.contains(url)
    }

    fn mark_merged(&self, url: &str, single_path: Option<&str>) {
        let mut st = self.state.lock().unwrap();
        st.merged.insert(url.to_string());
        st.seen_unmerged.remove(url);
        if let Some(p) = single_path {
            st.etags.remove(p);
        }
    }

    fn is_seen_unmerged(&self, url: &str) -> bool {
        self.state.lock().unwrap().seen_unmerged.contains(url)
    }

    fn mark_seen_unmerged(&self, url: &str) {
        self.state.lock().unwrap().seen_unmerged.insert(url.to_string());
    }

    fn prune_seen_unmerged(&self, active: &HashSet<&str>) {
        self.state.lock().unwrap().seen_unmerged.retain(|u| active.contains(u.as_str()));
    }

    /// GETs `path` and parses its JSON via `parse`, revalidating a cached copy via ETag when available.
    async fn fetch(&self, path: &str, parse: impl FnOnce(Value) -> Option<Cached>) -> Fetch {
        // Read `token_gen` before `self.config().token`: `set()` writes `cfg` before bumping
        // `token_gen`, so any request sent with an old token always sees `st.token_gen != gen`
        // when it finishes and skips mutating state cleared for the new token.
        let (gen, cached) = {
            let st = self.state.lock().unwrap();
            if st.paused_until.is_some_and(|t| Instant::now() < t) {
                return Fetch::Failed;
            }
            (st.token_gen, st.etags.get(path).cloned())
        };
        let mut req = self
            .http
            .get(format!("{}/{path}", self.api_base))
            .header(header::ACCEPT, "application/vnd.github+json")
            .header("x-github-api-version", "2022-11-28");
        if let Some(t) = self.config().token {
            req = req.bearer_auth(t);
        }
        if let Some((etag, _)) = &cached {
            req = req.header(header::IF_NONE_MATCH, etag);
        }
        let res = match req.send().await {
            Ok(r) => r,
            Err(e) => {
                self.pause_transient(gen, &format!("GitHub {path} failed: {e}"));
                return Fetch::Failed;
            }
        };

        let status = res.status();
        let headers = res.headers().clone();
        let header_num = |k: &str| headers.get(k)?.to_str().ok()?.parse::<u64>().ok();
        {
            let mut st = self.state.lock().unwrap();
            if st.token_gen != gen {
                return Fetch::Failed;
            }
            if let (Some(left), Some(limit)) = (header_num("x-ratelimit-remaining"), header_num("x-ratelimit-limit")) {
                st.rate = Some((left, limit));
                // Pause proactively once quota hits 0 so we don't fire another request just to get 403.
                if left == 0 && status != StatusCode::FORBIDDEN && status != StatusCode::TOO_MANY_REQUESTS {
                    let wait = reset_wait(&headers);
                    st.paused_until = Some(Instant::now() + wait);
                    drop(st);
                    let hint = if self.has_token() { "" } else { " (no GitHub token set: limit is 60/hour)" };
                    eprintln!("GitHub rate limit spent{hint}; pausing checks for {}s", wait.as_secs());
                }
            }
        }

        match status {
            StatusCode::NOT_MODIFIED => {
                let mut st = self.state.lock().unwrap();
                if st.token_gen != gen {
                    return Fetch::Failed;
                }
                st.transient_failures = 0;
                cached.map_or(Fetch::Failed, |(_, v)| Fetch::Found(v))
            }
            StatusCode::NOT_FOUND => {
                let mut st = self.state.lock().unwrap();
                if st.token_gen != gen {
                    return Fetch::Failed;
                }
                st.transient_failures = 0;
                st.etags.remove(path);
                Fetch::NotFound
            }
            s if s.is_success() => {
                let etag = headers.get(header::ETAG).and_then(|v| v.to_str().ok()).map(String::from);
                let Ok(body) = res.json::<Value>().await else { return Fetch::Failed };
                let Some(parsed) = parse(body) else { return Fetch::Failed };
                let mut st = self.state.lock().unwrap();
                if st.token_gen != gen {
                    return Fetch::Failed;
                }
                st.transient_failures = 0;
                if let Some(etag) = etag {
                    st.etags.insert(path.to_string(), (etag, parsed.clone()));
                }
                Fetch::Found(parsed)
            }
            StatusCode::UNAUTHORIZED => {
                let mut st = self.state.lock().unwrap();
                if st.token_gen != gen {
                    return Fetch::Failed;
                }
                st.transient_failures = 0;
                st.paused_until = Some(Instant::now() + UNAUTHORIZED_PAUSE);
                drop(st);
                eprintln!(
                    "GitHub rejected the token (HTTP 401); pausing checks for {}s (update github_token to retry)",
                    UNAUTHORIZED_PAUSE.as_secs()
                );
                Fetch::Failed
            }
            s if s.is_server_error() => {
                self.pause_transient(gen, &format!("GitHub {path} failed: HTTP {s}"));
                Fetch::Failed
            }
            s => {
                // GitHub's message says why, e.g. secondary rate limit or missing token permission.
                let msg = res.json::<Value>().await.ok().and_then(|b| b["message"].as_str().map(String::from));
                let mut st = self.state.lock().unwrap();
                if st.token_gen != gen {
                    return Fetch::Failed;
                }
                if let Some(wait) = rate_limit_wait(s, &headers, msg.as_deref()) {
                    st.paused_until = Some(Instant::now() + wait);
                    drop(st);
                    let hint = if self.has_token() { "" } else { " (no GitHub token set: limit is 60/hour)" };
                    eprintln!("GitHub rate limit hit{hint}; pausing checks for {}s", wait.as_secs());
                    return Fetch::Failed;
                }
                st.transient_failures = 0;
                drop(st);
                eprintln!("GitHub {path} failed: HTTP {s}{}", msg.map(|m| format!(": {m}")).unwrap_or_default());
                if s == StatusCode::FORBIDDEN { Fetch::Forbidden } else { Fetch::Failed }
            }
        }
    }

    /// Tag of the repo's latest published release. `None` if it has none, is backed off, or couldn't be reached.
    async fn latest_release(&self, owner_repo: &str) -> Option<String> {
        let key = format!("release:{owner_repo}");
        if self.is_backed_off(&key) {
            return None;
        }
        let interval = self.config().release_interval;
        match self
            .fetch(&format!("repos/{owner_repo}/releases/latest"), |v| {
                Some(Cached::Tag(v.get("tag_name").and_then(Value::as_str).map(String::from)))
            })
            .await
        {
            Fetch::Found(Cached::Tag(tag)) => {
                self.clear_backoff(&key);
                tag
            }
            // No releases yet, or a private repo the token can't see: back off so we don't burn quota every poll.
            Fetch::NotFound => {
                let (n, wait) = self.record_backoff(&key, RELEASE_BACKOFF_BASE, interval);
                if n == 1 {
                    eprintln!(
                        "release sync {owner_repo}: no release found (or private repo not readable by token); backing off for {}s",
                        wait.as_secs()
                    );
                }
                None
            }
            Fetch::Forbidden => {
                let (n, wait) = self.record_backoff(&key, RELEASE_BACKOFF_BASE, interval);
                if n == 1 {
                    eprintln!(
                        "release sync {owner_repo}: forbidden (check token permissions); backing off for {}s",
                        wait.as_secs()
                    );
                }
                None
            }
            _ => None,
        }
    }

    /// Checks a single PR via `/repos/{owner}/{repo}/pulls/{n}`.
    async fn check_single_pr(&self, owner_repo: &str, n: u64, url: &str, promote_repo: bool) {
        if self.is_merged(url) {
            return;
        }
        let repo_key = format!("pr:{owner_repo}");
        let pr_key = format!("pr:{owner_repo}#{n}");
        if self.is_backed_off(&repo_key) || self.is_backed_off(&pr_key) {
            return;
        }
        let path = format!("repos/{owner_repo}/pulls/{n}");
        let interval = self.config().interval;
        match self.fetch(&path, |v| v.get("merged").and_then(Value::as_bool).map(Cached::Merged)).await {
            Fetch::Found(Cached::Merged(true)) => {
                self.clear_backoff(&pr_key);
                self.mark_merged(url, Some(&path));
            }
            Fetch::Found(Cached::Merged(false)) => {
                self.clear_backoff(&pr_key);
                self.mark_seen_unmerged(url);
            }
            Fetch::NotFound => {
                // Two distinct PR 404s in the same repo almost certainly mean the repo itself is
                // private/unreadable, unless we already proved the repo readable via `check_repo_prs`.
                let repo_404 = promote_repo && {
                    let prefix = format!("{repo_key}#");
                    self.state
                        .lock()
                        .unwrap()
                        .backoffs
                        .iter()
                        .any(|(k, b)| k.starts_with(&prefix) && k != &pr_key && Instant::now() < b.until)
                };
                let target = if repo_404 { &repo_key } else { &pr_key };
                let (fails, wait) = self.record_backoff(target, PR_BACKOFF_BASE, interval);
                if fails == 1 {
                    eprintln!("PR check {url} failed: not found; backing off {target} for {}s", wait.as_secs());
                }
            }
            Fetch::Forbidden => {
                let (fails, wait) = self.record_backoff(&repo_key, PR_BACKOFF_BASE, interval);
                if fails == 1 {
                    eprintln!(
                        "PR check {owner_repo} forbidden (check token permissions); backing off repo for {}s",
                        wait.as_secs()
                    );
                }
            }
            _ => {}
        }
    }

    /// Checks all watched PRs for `owner_repo` in one `pulls?state=closed` request.
    ///
    /// ponytail: if >100 other PRs in one repo close between a watched PR merging and the next poll,
    /// `seen_unmerged` skips the per-PR fallback; paginate `pulls?state=closed` if a repo ever hits that velocity.
    async fn check_repo_prs(&self, owner_repo: &str, prs: &BTreeMap<u64, String>) {
        let repo_key = format!("pr:{owner_repo}");
        if self.is_backed_off(&repo_key) || self.is_paused() {
            return;
        }
        let path = format!(
            "repos/{owner_repo}/pulls?state=closed&sort=updated&direction=desc&per_page={CLOSED_PULLS_PAGE_SIZE}"
        );
        let interval = self.config().interval;
        let fetched = self
            .fetch(&path, |v| {
                let list: Vec<PullSummary> = serde_json::from_value(v).ok()?;
                let truncated = list.len() >= CLOSED_PULLS_PAGE_SIZE;
                let mut merged = HashSet::new();
                let mut closed_unmerged = HashSet::new();
                for p in list {
                    if p.merged_at.is_some() {
                        merged.insert(p.number);
                    } else {
                        closed_unmerged.insert(p.number);
                    }
                }
                Some(Cached::ClosedPulls { merged, closed_unmerged, truncated })
            })
            .await;

        match fetched {
            Fetch::Found(Cached::ClosedPulls { merged, closed_unmerged, truncated }) => {
                self.clear_backoff(&repo_key);
                for (&n, url) in prs {
                    if merged.contains(&n) {
                        self.clear_backoff(&format!("pr:{owner_repo}#{n}"));
                        self.mark_merged(url, Some(&format!("repos/{owner_repo}/pulls/{n}")));
                    } else if closed_unmerged.contains(&n) || !truncated {
                        self.mark_seen_unmerged(url);
                    } else if !self.is_seen_unmerged(url) {
                        if self.is_paused() {
                            break;
                        }
                        self.check_single_pr(owner_repo, n, url, false).await;
                    }
                }
            }
            Fetch::NotFound | Fetch::Forbidden => {
                let (fails, wait) = self.record_backoff(&repo_key, PR_BACKOFF_BASE, interval);
                if fails == 1 {
                    let why = if matches!(fetched, Fetch::Forbidden) {
                        "forbidden"
                    } else {
                        "not found (private repo not readable by token?)"
                    };
                    eprintln!("PR check {owner_repo} failed: {why}; backing off repo for {}s", wait.as_secs());
                }
            }
            _ => {}
        }
    }
}

fn reset_wait(h: &header::HeaderMap) -> Duration {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let reset = h
        .get("x-ratelimit-reset")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(now + 60);
    // +1s absorbs small clock skew so the first request after reset doesn't land a fraction early.
    Duration::from_secs(reset.saturating_sub(now).saturating_add(1))
}

/// How long to back off if `status` + headers/message say a rate limit was hit, primary or secondary.
fn rate_limit_wait(status: StatusCode, h: &header::HeaderMap, msg: Option<&str>) -> Option<Duration> {
    if status != StatusCode::FORBIDDEN && status != StatusCode::TOO_MANY_REQUESTS {
        return None;
    }
    let num = |k: &str| h.get(k).and_then(|v| v.to_str().ok()).and_then(|v| v.parse::<u64>().ok());
    if let Some(secs) = num("retry-after") {
        return Some(Duration::from_secs(secs.max(1)));
    }
    if num("x-ratelimit-remaining") == Some(0) {
        return Some(reset_wait(h));
    }
    // Secondary limits can return 429 or 403 without retry-after; GitHub asks clients to wait at least a minute.
    let secondary = msg.is_some_and(|m| m.to_ascii_lowercase().contains("rate limit"));
    (status == StatusCode::TOO_MANY_REQUESTS || secondary).then(|| Duration::from_secs(60))
}

/// Runs forever: checks open items with PR links every `interval`, syncs project versions
/// every `release_interval`. Both run once at startup; interval and token changes apply right away.
pub async fn run(st: AppState) {
    use tokio::time::{sleep_until, Instant};
    let (mut last_prs, mut last_releases): (Option<Instant>, Option<Instant>) = (None, None);
    let mut seen_token_gen = st.github.token_gen();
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
            _ = st.github.reconfigured.notified() => {
                let gen = st.github.token_gen();
                if gen != seen_token_gen {
                    seen_token_gen = gen;
                    last_prs = None;
                    last_releases = None;
                }
            }
            _ = shutdown.changed() => return,
        }
    }
}

/// Checks one item, or all open items with PR links, closing those whose PRs all merged.
pub async fn check(st: &AppState, only: Option<i64>) {
    if st.github.is_paused() {
        return;
    }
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
    if only.is_none() {
        let active: HashSet<&str> = rows.iter().flat_map(|(_, _, _, urls)| urls.iter().map(String::as_str)).collect();
        st.github.prune_seen_unmerged(&active);
    }
    if rows.is_empty() {
        return;
    }

    // Group unmerged PRs by repo, deduplicating shared PR URLs across items and skipping items
    // that already have a backed-off or unparseable PR (they can't close on this tick anyway).
    let mut by_repo: BTreeMap<String, BTreeMap<u64, String>> = BTreeMap::new();
    for (_, _, status, urls) in &rows {
        if is_closed(status) {
            continue;
        }
        let mut needed: Vec<(String, u64, &str)> = Vec::new();
        let mut can_close = true;
        for u in urls {
            if st.github.is_merged(u) {
                continue;
            }
            let Some((owner, repo, n)) = parse_github_pr(u) else {
                can_close = false;
                break;
            };
            let owner_repo = format!("{owner}/{repo}");
            if st.github.is_backed_off(&format!("pr:{owner_repo}"))
                || st.github.is_backed_off(&format!("pr:{owner_repo}#{n}"))
            {
                can_close = false;
                break;
            }
            needed.push((owner_repo, n, u.as_str()));
        }
        if can_close {
            for (owner_repo, n, u) in needed {
                by_repo.entry(owner_repo).or_default().entry(n).or_insert_with(|| u.to_string());
            }
        }
    }

    for (owner_repo, prs) in &by_repo {
        if st.github.is_paused() {
            break;
        }
        if prs.len() == 1 {
            let (&n, url) = prs.iter().next().unwrap();
            st.github.check_single_pr(owner_repo, n, url, true).await;
        } else {
            st.github.check_repo_prs(owner_repo, prs).await;
        }
    }

    for (id, slug, status, urls) in rows {
        if is_closed(&status) || !urls.iter().all(|u| st.github.is_merged(u)) {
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
    if st.github.is_paused() {
        return;
    }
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
    let mut seen: HashMap<String, Option<String>> = HashMap::new();
    for (slug, repo, version, next) in rows {
        if st.github.is_paused() {
            break;
        }
        let owner_repo = repo.trim_start_matches("github.com/");
        if only.is_some() {
            st.github.clear_backoff(&format!("release:{owner_repo}"));
        }
        let tag = match seen.get(owner_repo) {
            Some(cached) => cached.clone(),
            None => {
                let fetched = st.github.latest_release(owner_repo).await;
                seen.insert(owner_repo.to_string(), fetched.clone());
                fetched
            }
        };
        let Some(tag) = tag else {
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
    use axum::{
        extract::State,
        http::{HeaderMap, HeaderValue},
        response::IntoResponse,
        routing::get,
        Json, Router,
    };
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    };

    fn headers(pairs: &[(&'static str, &str)]) -> header::HeaderMap {
        pairs.iter().map(|(k, v)| (header::HeaderName::from_static(k), v.parse().unwrap())).collect()
    }

    fn test_cfg(token: Option<&str>) -> GitHubConfig {
        GitHubConfig {
            token: token.map(String::from),
            interval: Duration::from_secs(300),
            release_interval: Duration::from_secs(3600),
        }
    }

    async fn spawn_mock(app: Router) -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        format!("http://{addr}")
    }

    #[test]
    fn backs_off_only_on_rate_limits() {
        let none = headers(&[]);
        assert_eq!(rate_limit_wait(StatusCode::INTERNAL_SERVER_ERROR, &none, None), None);
        // A plain 403 (e.g. no access to a private repo) is not a rate limit.
        assert_eq!(
            rate_limit_wait(StatusCode::FORBIDDEN, &headers(&[("x-ratelimit-remaining", "12")]), Some("Forbidden")),
            None
        );
        assert_eq!(
            rate_limit_wait(StatusCode::FORBIDDEN, &headers(&[("retry-after", "30")]), None),
            Some(Duration::from_secs(30))
        );
        assert_eq!(rate_limit_wait(StatusCode::TOO_MANY_REQUESTS, &none, None), Some(Duration::from_secs(60)));
        assert_eq!(
            rate_limit_wait(StatusCode::FORBIDDEN, &none, Some("You have exceeded a secondary rate limit")),
            Some(Duration::from_secs(60))
        );
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
        let reset = (now + 600).to_string();
        let wait = rate_limit_wait(
            StatusCode::FORBIDDEN,
            &headers(&[("x-ratelimit-remaining", "0"), ("x-ratelimit-reset", &reset)]),
            None,
        )
        .unwrap();
        assert!((599..=601).contains(&wait.as_secs()));
    }

    #[tokio::test]
    async fn batches_repo_prs_with_etag_and_single_fallback_when_truncated() {
        let list_hits = Arc::new(AtomicUsize::new(0));
        let pr_hits = Arc::new(AtomicUsize::new(0));
        let app = Router::new()
            .route(
                "/repos/o/r/pulls",
                get({
                    let hits = list_hits.clone();
                    move |hdrs: HeaderMap| {
                        let hits = hits.clone();
                        async move {
                            hits.fetch_add(1, Ordering::SeqCst);
                            if hdrs.get(header::IF_NONE_MATCH).and_then(|v| v.to_str().ok()) == Some("\"v1\"") {
                                return StatusCode::NOT_MODIFIED.into_response();
                            }
                            let mut list: Vec<Value> = (100..198)
                                .map(|n| serde_json::json!({"number": n, "merged_at": "2026-01-01T00:00:00Z"}))
                                .collect();
                            list.push(serde_json::json!({"number": 10, "merged_at": "2026-01-02T00:00:00Z"}));
                            list.push(serde_json::json!({"number": 11, "merged_at": null}));
                            assert_eq!(list.len(), 100);
                            let mut resp = Json(list).into_response();
                            resp.headers_mut().insert(header::ETAG, HeaderValue::from_static("\"v1\""));
                            resp
                        }
                    }
                }),
            )
            .route(
                "/repos/o/r/pulls/12",
                get({
                    let hits = pr_hits.clone();
                    move || {
                        let hits = hits.clone();
                        async move {
                            hits.fetch_add(1, Ordering::SeqCst);
                            Json(serde_json::json!({"merged": false}))
                        }
                    }
                }),
            );
        let base = spawn_mock(app).await;
        let gh = GitHub::new_with_base(test_cfg(Some("tok")), base);

        let prs = BTreeMap::from([
            (10, "https://github.com/o/r/pull/10".to_string()),
            (11, "https://github.com/o/r/pull/11".to_string()),
            (12, "https://github.com/o/r/pull/12".to_string()),
        ]);

        // First poll: 1 repo list call + 1 fallback for #12 (missing from truncated 100-item list).
        gh.check_repo_prs("o/r", &prs).await;
        assert!(gh.is_merged("https://github.com/o/r/pull/10"));
        assert!(!gh.is_merged("https://github.com/o/r/pull/11"));
        assert!(!gh.is_merged("https://github.com/o/r/pull/12"));
        assert_eq!(list_hits.load(Ordering::SeqCst), 1);
        assert_eq!(pr_hits.load(Ordering::SeqCst), 1);

        // Second poll: 1 conditional list call (304), 0 fallback calls (#11 and #12 are known unmerged).
        let remaining = BTreeMap::from([
            (11, "https://github.com/o/r/pull/11".to_string()),
            (12, "https://github.com/o/r/pull/12".to_string()),
        ]);
        gh.check_repo_prs("o/r", &remaining).await;
        assert_eq!(list_hits.load(Ordering::SeqCst), 2);
        assert_eq!(pr_hits.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn backs_off_on_404_and_resets_when_token_changes() {
        let hits = Arc::new(AtomicUsize::new(0));
        let app = Router::new()
            .route(
                "/repos/o/priv/pulls",
                get(|State(hits): State<Arc<AtomicUsize>>, hdrs: HeaderMap| async move {
                    hits.fetch_add(1, Ordering::SeqCst);
                    if hdrs.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()) == Some("Bearer good") {
                        Json(serde_json::json!([{"number": 1, "merged_at": "2026-01-01T00:00:00Z"}])).into_response()
                    } else {
                        StatusCode::NOT_FOUND.into_response()
                    }
                }),
            )
            .with_state(hits.clone());
        let base = spawn_mock(app).await;
        let gh = GitHub::new_with_base(test_cfg(Some("bad")), base);
        let prs = BTreeMap::from([
            (1, "https://github.com/o/priv/pull/1".to_string()),
            (2, "https://github.com/o/priv/pull/2".to_string()),
        ]);

        gh.check_repo_prs("o/priv", &prs).await;
        assert_eq!(hits.load(Ordering::SeqCst), 1);
        assert!(gh.is_backed_off("pr:o/priv"));

        // Second attempt is skipped by backoff without touching GitHub.
        gh.check_repo_prs("o/priv", &prs).await;
        assert_eq!(hits.load(Ordering::SeqCst), 1);

        // Changing the token clears backoffs, bumps token_gen, and immediately lets the check succeed.
        let gen_before = gh.token_gen();
        gh.set(test_cfg(Some("good")));
        assert_eq!(gh.token_gen(), gen_before + 1);
        assert!(!gh.is_backed_off("pr:o/priv"));

        gh.check_repo_prs("o/priv", &prs).await;
        assert_eq!(hits.load(Ordering::SeqCst), 2);
        assert!(gh.is_merged("https://github.com/o/priv/pull/1"));
    }

    #[tokio::test]
    async fn pauses_globally_on_401_5xx_and_zero_remaining() {
        let hits = Arc::new(AtomicUsize::new(0));
        let app = Router::new()
            .route(
                "/repos/o/unauth/releases/latest",
                get({
                    let hits = hits.clone();
                    move || {
                        let hits = hits.clone();
                        async move {
                            hits.fetch_add(1, Ordering::SeqCst);
                            StatusCode::UNAUTHORIZED
                        }
                    }
                }),
            )
            .route(
                "/repos/o/down/releases/latest",
                get({
                    let hits = hits.clone();
                    move || {
                        let hits = hits.clone();
                        async move {
                            hits.fetch_add(1, Ordering::SeqCst);
                            StatusCode::BAD_GATEWAY
                        }
                    }
                }),
            )
            .route(
                "/repos/o/last/releases/latest",
                get({
                    let hits = hits.clone();
                    move || {
                        let hits = hits.clone();
                        async move {
                            hits.fetch_add(1, Ordering::SeqCst);
                            let reset = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs() + 120;
                            let mut resp = Json(serde_json::json!({"tag_name": "v1.2.3"})).into_response();
                            let h = resp.headers_mut();
                            h.insert("x-ratelimit-remaining", HeaderValue::from_static("0"));
                            h.insert("x-ratelimit-limit", HeaderValue::from_static("5000"));
                            h.insert("x-ratelimit-reset", HeaderValue::from_str(&reset.to_string()).unwrap());
                            resp
                        }
                    }
                }),
            );
        let base = spawn_mock(app).await;
        let gh = GitHub::new_with_base(test_cfg(Some("t1")), base);

        // 401 pauses globally.
        assert_eq!(gh.latest_release("o/unauth").await, None);
        assert!(gh.is_paused());
        assert_eq!(gh.latest_release("o/last").await, None);
        assert_eq!(hits.load(Ordering::SeqCst), 1);

        // Token change clears pause; 502 pauses transiently.
        gh.set(test_cfg(Some("t2")));
        assert_eq!(gh.latest_release("o/down").await, None);
        assert!(gh.is_paused());
        assert_eq!(gh.latest_release("o/last").await, None);
        assert_eq!(hits.load(Ordering::SeqCst), 2);

        // Token change clears pause; 200 with remaining=0 returns the tag AND pauses subsequent calls.
        gh.set(test_cfg(Some("t3")));
        assert_eq!(gh.latest_release("o/last").await.as_deref(), Some("v1.2.3"));
        assert!(gh.is_paused());
        assert_eq!(gh.latest_release("o/down").await, None);
        assert_eq!(hits.load(Ordering::SeqCst), 3);
    }

    #[tokio::test]
    async fn fallback_404s_do_not_back_off_readable_repo() {
        let app = Router::new()
            .route(
                "/repos/o/big/pulls",
                get(|| async {
                    let list: Vec<Value> = (100..200)
                        .map(|n| serde_json::json!({"number": n, "merged_at": "2026-01-01T00:00:00Z"}))
                        .collect();
                    Json(list)
                }),
            )
            .route("/repos/o/big/pulls/1", get(|| async { StatusCode::NOT_FOUND }))
            .route("/repos/o/big/pulls/2", get(|| async { StatusCode::NOT_FOUND }))
            .route("/repos/o/big/pulls/3", get(|| async { Json(serde_json::json!({"merged": true})) }));
        let base = spawn_mock(app).await;
        let gh = GitHub::new_with_base(test_cfg(Some("tok")), base);

        let prs = BTreeMap::from([
            (1, "https://github.com/o/big/pull/1".to_string()),
            (2, "https://github.com/o/big/pull/2".to_string()),
            (3, "https://github.com/o/big/pull/3".to_string()),
        ]);
        gh.check_repo_prs("o/big", &prs).await;
        assert!(!gh.is_backed_off("pr:o/big"));
        assert!(gh.is_backed_off("pr:o/big#1"));
        assert!(gh.is_backed_off("pr:o/big#2"));
        assert!(gh.is_merged("https://github.com/o/big/pull/3"));
    }

    #[tokio::test]
    async fn stale_inflight_response_does_not_poison_new_token() {
        let entered = Arc::new(Notify::new());
        let release = Arc::new(Notify::new());
        let app = Router::new().route(
            "/repos/o/r/releases/latest",
            get({
                let entered = entered.clone();
                let release = release.clone();
                move || {
                    let entered = entered.clone();
                    let release = release.clone();
                    async move {
                        entered.notify_one();
                        release.notified().await;
                        StatusCode::UNAUTHORIZED
                    }
                }
            }),
        );
        let base = spawn_mock(app).await;
        let gh = Arc::new(GitHub::new_with_base(test_cfg(Some("old")), base));

        let req = tokio::spawn({
            let gh = gh.clone();
            async move { gh.latest_release("o/r").await }
        });
        entered.notified().await;
        // User swaps the token while the old-token request is still in flight.
        gh.set(test_cfg(Some("new")));
        release.notify_one();
        assert_eq!(req.await.unwrap(), None);
        assert!(!gh.is_paused());
    }
}
