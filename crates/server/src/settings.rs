//! Runtime settings: saved in the `settings` table, editable from the dashboard, applied
//! without a restart. Precedence per key: saved setting, then env var, then built-in default.
//! A saved empty string counts, so the dashboard can blank out a key the env file sets.

use crate::{ai::AiConfig, prs, AppState};
use axum::{extract::State, http::StatusCode, routing::{get, post}, Json, Router};
use shared::{AiProbeRequest, AiTestResponse, SettingDto, SettingsResponse};
use std::{collections::HashMap, time::{Duration, Instant}};

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Bool,
    Text,
    Url,
    Secret,
    Secs { min: u64 },
    Float { min: f64, max: f64 },
}

struct Def {
    key: &'static str,
    env: &'static str,
    default: &'static str,
    kind: Kind,
}

const DEFS: &[Def] = &[
    Def { key: "ai_enabled", env: "AI_ENABLED", default: "true", kind: Kind::Bool },
    Def { key: "ai_base_url", env: "AI_BASE_URL", default: "", kind: Kind::Url },
    Def { key: "ai_model", env: "AI_MODEL", default: "default", kind: Kind::Text },
    Def { key: "ai_api_key", env: "AI_API_KEY", default: "", kind: Kind::Secret },
    Def { key: "ai_temperature", env: "AI_TEMPERATURE", default: "0.2", kind: Kind::Float { min: 0.0, max: 2.0 } },
    Def { key: "ai_timeout_secs", env: "AI_TIMEOUT_SECS", default: "90", kind: Kind::Secs { min: 5 } },
    Def { key: "summary_delay_secs", env: "SUMMARY_DELAY_SECS", default: "15", kind: Kind::Secs { min: 0 } },
    Def { key: "github_token", env: "GITHUB_TOKEN", default: "", kind: Kind::Secret },
    Def { key: "pr_poll_secs", env: "PR_POLL_SECS", default: "300", kind: Kind::Secs { min: prs::MIN_PR_POLL_SECS } },
    Def {
        key: "release_poll_secs",
        env: "RELEASE_POLL_SECS",
        default: "3600",
        kind: Kind::Secs { min: prs::MIN_RELEASE_POLL_SECS },
    },
];

fn def(key: &str) -> Option<&'static Def> {
    DEFS.iter().find(|d| d.key == key)
}

/// Checks and canonicalizes a value for `d`.
fn validate(d: &Def, raw: &str) -> Result<String, String> {
    let v = raw.trim();
    match d.kind {
        Kind::Bool => match v {
            "true" | "1" | "on" => Ok("true".into()),
            "false" | "0" | "off" => Ok("false".into()),
            _ => Err(format!("{}: expected true or false", d.key)),
        },
        Kind::Text | Kind::Secret => Ok(v.into()),
        Kind::Url if v.is_empty() || v.starts_with("http://") || v.starts_with("https://") => {
            Ok(v.trim_end_matches('/').into())
        }
        Kind::Url => Err(format!("{}: must start with http:// or https://", d.key)),
        Kind::Secs { min } => match v.parse::<u64>() {
            Ok(n) if n >= min => Ok(n.to_string()),
            _ => Err(format!("{}: expected a whole number of seconds, at least {min}", d.key)),
        },
        Kind::Float { min, max } => match v.parse::<f64>() {
            Ok(n) if (min..=max).contains(&n) => Ok(n.to_string()),
            _ => Err(format!("{}: expected a number from {min} to {max}", d.key)),
        },
    }
}

fn env(key: &str) -> Option<String> {
    std::env::var(key).ok().filter(|v| !v.trim().is_empty())
}

/// Effective values with their source, after applying precedence.
pub struct Resolved(HashMap<&'static str, (String, &'static str)>);

impl Resolved {
    fn new(saved: &HashMap<String, String>) -> Self {
        let map = DEFS
            .iter()
            .map(|d| {
                // Env values go through the same check; a malformed one falls back to the default.
                let from_env = env(d.env).and_then(|v| validate(d, &v).ok());
                let (v, src) = match (saved.get(d.key), from_env) {
                    (Some(v), _) => (v.clone(), "settings"),
                    (None, Some(v)) => (v, "env"),
                    (None, None) => (d.default.to_string(), "default"),
                };
                (d.key, (v, src))
            })
            .collect();
        Self(map)
    }

    fn get(&self, key: &str) -> &str {
        &self.0[key].0
    }

    fn opt(&self, key: &str) -> Option<String> {
        Some(self.get(key).to_string()).filter(|v| !v.is_empty())
    }

    fn secs(&self, key: &str) -> Duration {
        Duration::from_secs(self.get(key).parse().unwrap_or(0))
    }

    pub fn ai(&self) -> AiConfig {
        AiConfig {
            enabled: self.get("ai_enabled") == "true",
            base_url: self.opt("ai_base_url"),
            model: self.opt("ai_model").unwrap_or_else(|| "default".into()),
            api_key: self.opt("ai_api_key"),
            temperature: self.get("ai_temperature").parse().unwrap_or(0.2),
            timeout: self.secs("ai_timeout_secs"),
            summary_delay: self.secs("summary_delay_secs"),
        }
    }

    pub fn github(&self) -> prs::GitHubConfig {
        prs::GitHubConfig {
            token: self.opt("github_token"),
            interval: self.secs("pr_poll_secs"),
            release_interval: self.secs("release_poll_secs"),
        }
    }

    fn dto(&self) -> std::collections::BTreeMap<String, SettingDto> {
        DEFS.iter()
            .map(|d| {
                let (v, src) = &self.0[d.key];
                let secret = d.kind == Kind::Secret;
                let dto = SettingDto {
                    value: if secret { String::new() } else { v.clone() },
                    source: src.to_string(),
                    secret,
                    is_set: !v.is_empty(),
                    env: d.env.into(),
                    env_set: env(d.env).is_some(),
                };
                (d.key.to_string(), dto)
            })
            .collect()
    }
}

/// Reads saved settings and resolves them against env and defaults.
pub async fn load(db: &sqlx::PgPool) -> Result<Resolved, sqlx::Error> {
    let rows: Vec<(String, String)> = sqlx::query_as("SELECT key, value FROM settings").fetch_all(db).await?;
    // Keys from an older or newer build that this one doesn't know are ignored.
    let saved = rows
        .into_iter()
        .filter_map(|(k, v)| def(&k).and_then(|d| validate(d, &v).ok()).map(|v| (k, v)))
        .collect();
    Ok(Resolved::new(&saved))
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/settings", get(get_settings).put(put_settings))
        .route("/settings/ai/test", post(test_ai))
        .route("/settings/ai/models", post(list_models))
}

type Res<T> = Result<Json<T>, (StatusCode, String)>;

fn internal(e: sqlx::Error) -> (StatusCode, String) {
    eprintln!("settings: {e}");
    (StatusCode::INTERNAL_SERVER_ERROR, "database error".into())
}

fn response(st: &AppState, r: &Resolved) -> SettingsResponse {
    SettingsResponse {
        values: r.dto(),
        ai_enabled: st.ai.enabled(),
        auth_required: st.token.is_some(),
        github_rate: st.github.rate(),
    }
}

async fn get_settings(State(st): State<AppState>) -> Res<SettingsResponse> {
    let r = load(&st.db).await.map_err(internal)?;
    Ok(Json(response(&st, &r)))
}

/// Body maps keys to a new value, or `null` to drop the saved value and fall back to env.
/// All keys are checked before anything is written.
async fn put_settings(
    State(st): State<AppState>,
    Json(patch): Json<HashMap<String, Option<String>>>,
) -> Res<SettingsResponse> {
    let mut writes = Vec::with_capacity(patch.len());
    for (k, v) in &patch {
        let d = def(k).ok_or((StatusCode::BAD_REQUEST, format!("unknown setting: {k}")))?;
        let v = v.as_deref().map(|v| validate(d, v)).transpose().map_err(|e| (StatusCode::BAD_REQUEST, e))?;
        writes.push((d.key, v));
    }
    let mut tx = st.db.begin().await.map_err(internal)?;
    for (k, v) in &writes {
        let q = match v {
            Some(v) => sqlx::query(
                "INSERT INTO settings (key, value) VALUES ($1, $2)
                 ON CONFLICT (key) DO UPDATE SET value = EXCLUDED.value, updated_at = now()",
            )
            .bind(k)
            .bind(v),
            None => sqlx::query("DELETE FROM settings WHERE key = $1").bind(k),
        };
        q.execute(&mut *tx).await.map_err(internal)?;
    }
    tx.commit().await.map_err(internal)?;
    let r = load(&st.db).await.map_err(internal)?;
    apply(&st, &r);
    eprintln!("settings updated: {}", writes.iter().map(|(k, _)| *k).collect::<Vec<_>>().join(", "));
    Ok(Json(response(&st, &r)))
}

pub fn apply(st: &AppState, r: &Resolved) {
    st.ai.set(r.ai());
    st.github.set(r.github());
}

/// Saved AI config with the probe's unsaved fields laid over it.
async fn probe_config(st: &AppState, p: AiProbeRequest) -> Result<AiConfig, (StatusCode, String)> {
    let mut cfg = load(&st.db).await.map_err(internal)?.ai();
    if let Some(u) = p.base_url {
        let u = validate(def("ai_base_url").unwrap(), &u).map_err(|e| (StatusCode::BAD_REQUEST, e))?;
        cfg.base_url = Some(u);
    }
    if let Some(m) = p.model.filter(|m| !m.trim().is_empty()) {
        cfg.model = m.trim().into();
    }
    if let Some(k) = p.api_key {
        cfg.api_key = Some(k);
    }
    Ok(cfg)
}

async fn test_ai(State(st): State<AppState>, Json(p): Json<AiProbeRequest>) -> Res<AiTestResponse> {
    let cfg = probe_config(&st, p).await?;
    let started = Instant::now();
    let out = st.ai.chat_with(&cfg, "You are a health check. Reply with the single word OK.", "ping").await;
    let latency_ms = started.elapsed().as_millis() as u64;
    Ok(Json(match out {
        Ok(reply) => AiTestResponse { ok: true, latency_ms, reply: Some(reply), error: None },
        Err(e) => AiTestResponse { ok: false, latency_ms, reply: None, error: Some(e) },
    }))
}

async fn list_models(State(st): State<AppState>, Json(p): Json<AiProbeRequest>) -> Res<Vec<String>> {
    let cfg = probe_config(&st, p).await?;
    st.ai.models(&cfg).await.map(Json).map_err(|e| (StatusCode::BAD_GATEWAY, e))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_values() {
        let d = |k| def(k).unwrap();
        assert_eq!(validate(d("ai_enabled"), " on ").as_deref(), Ok("true"));
        assert!(validate(d("ai_enabled"), "maybe").is_err());
        assert_eq!(validate(d("ai_base_url"), "http://x:1/v1/").as_deref(), Ok("http://x:1/v1"));
        assert!(validate(d("ai_base_url"), "x:1/v1").is_err());
        assert!(validate(d("pr_poll_secs"), "30").is_err());
        assert_eq!(validate(d("pr_poll_secs"), "600").as_deref(), Ok("600"));
        assert!(validate(d("ai_temperature"), "3").is_err());
    }

    #[test]
    fn saved_value_beats_default_and_empty_counts() {
        let saved = HashMap::from([("ai_base_url".to_string(), String::new()), ("ai_model".into(), "m".into())]);
        let r = Resolved::new(&saved);
        assert_eq!(r.0["ai_base_url"], (String::new(), "settings"));
        assert_eq!(r.ai().model, "m");
        assert!(r.ai().base_url.is_none());
        assert_eq!(r.0["ai_temperature"].1, "default");
        assert!(!r.dto()["ai_api_key"].is_set);
    }
}
