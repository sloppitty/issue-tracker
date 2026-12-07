mod ai;
mod api;
mod auth;
mod live;
mod prs;

use axum::{http::StatusCode, middleware, routing::get, Router};
use sqlx::postgres::PgPoolOptions;
use std::{collections::HashMap, path::PathBuf, sync::Arc};
use tokio::{
    sync::{broadcast, watch, Mutex},
    task::JoinHandle,
};
use tower_http::services::{ServeDir, ServeFile};

#[derive(Clone)]
pub struct AppState {
    pub db: sqlx::PgPool,
    pub token: Option<Arc<str>>,
    pub ai: Arc<ai::AiClient>,
    /// Pending debounced summary refreshes, keyed by project slug.
    pub refreshes: Arc<Mutex<HashMap<String, JoinHandle<()>>>>,
    /// Slug of every project that just changed, fanned out to dashboard SSE streams.
    pub changes: broadcast::Sender<Arc<str>>,
    /// Asks GitHub whether linked PRs have merged.
    pub github: Arc<prs::GitHub>,
    /// Signalled on shutdown so open SSE streams end.
    pub shutdown: watch::Receiver<()>,
}

impl AppState {
    /// Tells connected dashboards that `slug` changed. A no-op when nobody is listening.
    pub fn notify(&self, slug: &str) {
        let _ = self.changes.send(slug.into());
    }
}

fn env(key: &str) -> Option<String> {
    std::env::var(key).ok().filter(|v| !v.trim().is_empty())
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let database_url = env("DATABASE_URL").ok_or("DATABASE_URL is required")?;
    let bind = env("BIND_ADDR").unwrap_or_else(|| "0.0.0.0:8080".into());

    let db = PgPoolOptions::new()
        .max_connections(10)
        .connect(&database_url)
        .await?;
    sqlx::migrate!("../../migrations").run(&db).await?;

    let (shutdown_tx, shutdown) = watch::channel(());
    let state = AppState {
        db,
        token: env("TRACKER_TOKEN").map(Into::into),
        ai: Arc::new(ai::AiClient::new(
            env("AI_BASE_URL"),
            env("AI_MODEL").unwrap_or_else(|| "default".into()),
            env("AI_API_KEY"),
        )),
        refreshes: Arc::default(),
        changes: broadcast::channel(64).0,
        github: Arc::new(prs::GitHub::new(
            env("GITHUB_TOKEN"),
            env("PR_POLL_SECS").and_then(|s| s.parse().ok()).unwrap_or(300),
            env("RELEASE_POLL_SECS").and_then(|s| s.parse().ok()).unwrap_or(3600),
        )),
        shutdown,
    };
    if state.github.has_token() {
        eprintln!("GitHub: using GITHUB_TOKEN");
    } else {
        eprintln!("GitHub: no GITHUB_TOKEN, PR and release checks are limited to 60 requests/hour");
    }
    tokio::spawn(prs::run(state.clone()));

    let public = Router::new()
        .route("/health", get(|| async { axum::Json(serde_json::json!({ "ok": true })) }))
        .merge(auth::routes());
    let protected = api::routes().merge(live::routes()).route_layer(middleware::from_fn_with_state(
        state.clone(),
        auth::require_auth,
    ));
    let api = public
        .merge(protected)
        .fallback(|| async { (StatusCode::NOT_FOUND, "not found") });

    let mut app = Router::new().nest("/api", api);
    if let Some(dir) = env("STATIC_DIR").map(PathBuf::from).filter(|d| d.is_dir()) {
        let spa = ServeDir::new(&dir).fallback(ServeFile::new(dir.join("index.html")));
        app = app.fallback_service(spa);
        eprintln!("serving SPA from {}", dir.display());
    }

    let listener = tokio::net::TcpListener::bind(&bind).await?;
    eprintln!("tracker listening on {bind}");
    axum::serve(listener, app.with_state(state))
        .with_graceful_shutdown(async move {
            shutdown_signal().await;
            let _ = shutdown_tx.send(());
        })
        .await?;
    Ok(())
}

/// Resolves on Ctrl-C or SIGTERM. SIGTERM matters in containers: the server runs as PID 1
/// there, and the kernel drops signals to PID 1 that have no handler, so `docker stop`
/// would otherwise wait out its grace period and SIGKILL us.
async fn shutdown_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{signal, SignalKind};
        let mut term = signal(SignalKind::terminate()).expect("install SIGTERM handler");
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = term.recv() => {}
        }
    }
    #[cfg(not(unix))]
    let _ = tokio::signal::ctrl_c().await;
}
