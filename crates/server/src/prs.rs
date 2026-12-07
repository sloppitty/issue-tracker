//! Talks to GitHub: closes items once their linked PRs merge, and keeps each project's
//! version in step with its repo's latest release.

use crate::AppState;
use serde::Deserialize;
use shared::{default_next_version, is_closed, parse_github_pr};
use std::time::Duration;

pub struct GitHub {
    http: reqwest::Client,
    token: Option<String>,
    pub interval: Duration,
}

impl GitHub {
    pub fn new(token: Option<String>, interval_secs: u64) -> Self {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(20))
            .user_agent("trk-server")
            .build()
            .expect("build http client");
        Self { http, token, interval: Duration::from_secs(interval_secs.max(30)) }
    }

    fn get(&self, path: &str) -> reqwest::RequestBuilder {
        let req = self
            .http
            .get(format!("https://api.github.com/{path}"))
            .header("Accept", "application/vnd.github+json");
        match &self.token {
            Some(t) => req.bearer_auth(t),
            None => req,
        }
    }

    /// Tag of the repo's latest published release. `None` if it has none or GitHub couldn't be reached.
    async fn latest_release(&self, owner_repo: &str) -> Option<String> {
        #[derive(Deserialize)]
        struct Release {
            tag_name: String,
        }
        let res = self.get(&format!("repos/{owner_repo}/releases/latest")).send().await;
        match res.and_then(|r| r.error_for_status()) {
            Ok(r) => r.json::<Release>().await.ok().map(|r| r.tag_name),
            // No releases yet: nothing to sync, and not worth logging every tick.
            Err(e) if e.status() == Some(reqwest::StatusCode::NOT_FOUND) => None,
            Err(e) => {
                eprintln!("release check {owner_repo} failed: {e}");
                None
            }
        }
    }

    /// `Some(true)` merged, `Some(false)` not merged (yet), `None` couldn't tell.
    async fn merged(&self, url: &str) -> Option<bool> {
        #[derive(Deserialize)]
        struct Pull {
            merged: bool,
        }
        let (owner, repo, n) = parse_github_pr(url)?;
        let res = self.get(&format!("repos/{owner}/{repo}/pulls/{n}")).send().await;
        match res.and_then(|r| r.error_for_status()) {
            Ok(r) => r.json::<Pull>().await.ok().map(|p| p.merged),
            Err(e) => {
                eprintln!("PR check {url} failed: {e}");
                None
            }
        }
    }
}

/// Runs forever: each interval, checks every open item with PR links and syncs project versions.
pub async fn run(st: AppState) {
    let mut tick = tokio::time::interval(st.github.interval);
    let mut shutdown = st.shutdown.clone();
    loop {
        tokio::select! {
            _ = tick.tick() => {
                check(&st, None).await;
                sync_versions(&st, None).await;
            }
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
        if tag == version {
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
