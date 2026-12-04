mod ai;
mod api;
mod auth;

use axum::{http::StatusCode, middleware, routing::get, Router};
use sqlx::postgres::PgPoolOptions;
use std::{collections::HashMap, path::PathBuf, sync::Arc};
use tokio::{sync::Mutex, task::JoinHandle};
use tower_http::services::{ServeDir, ServeFile};

#[derive(Clone)]
pub struct AppState {
    pub db: sqlx::PgPool,
    pub token: Option<Arc<str>>,
    pub ai: Arc<ai::AiClient>,
    /// Pending debounced summary refreshes, keyed by project slug.
    pub refreshes: Arc<Mutex<HashMap<String, JoinHandle<()>>>>,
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

    let state = AppState {
        db,
        token: env("TRACKER_TOKEN").map(Into::into),
        ai: Arc::new(ai::AiClient::new(
            env("AI_BASE_URL"),
            env("AI_MODEL").unwrap_or_else(|| "default".into()),
            env("AI_API_KEY"),
        )),
        refreshes: Arc::default(),
    };

    let public = Router::new()
        .route("/health", get(|| async { axum::Json(serde_json::json!({ "ok": true })) }))
        .merge(auth::routes());
    let protected = api::routes().route_layer(middleware::from_fn_with_state(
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
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await?;
    Ok(())
}
