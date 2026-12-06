//! Watches the GitHub PRs linked to open items and marks an item done once all are merged.

use crate::AppState;
use serde::Deserialize;
use shared::{is_closed, parse_github_pr};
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

    /// `Some(true)` merged, `Some(false)` not merged (yet), `None` couldn't tell.
    async fn merged(&self, url: &str) -> Option<bool> {
        #[derive(Deserialize)]
        struct Pull {
            merged: bool,
        }
        let (owner, repo, n) = parse_github_pr(url)?;
        let mut req = self
            .http
            .get(format!("https://api.github.com/repos/{owner}/{repo}/pulls/{n}"))
            .header("Accept", "application/vnd.github+json");
        if let Some(t) = &self.token {
            req = req.bearer_auth(t);
        }
        match req.send().await.and_then(|r| r.error_for_status()) {
            Ok(r) => r.json::<Pull>().await.ok().map(|p| p.merged),
            Err(e) => {
                eprintln!("PR check {url} failed: {e}");
                None
            }
        }
    }
}

/// Runs forever, checking every open item with PR links each interval.
pub async fn run(st: AppState) {
    let mut tick = tokio::time::interval(st.github.interval);
    let mut shutdown = st.shutdown.clone();
    loop {
        tokio::select! {
            _ = tick.tick() => check(&st, None).await,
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
