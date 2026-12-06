use crate::AppState;
use axum::{
    extract::{Request, State},
    http::{header, HeaderMap, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use shared::{AuthStatusResponse, LoginRequest};

const COOKIE: &str = "trk_session";

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/auth/status", get(status))
        .route("/auth/login", post(login))
        .route("/auth/logout", post(logout))
}

/// Constant-time comparison (length is not secret).
pub fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// Token presented via `Authorization: Bearer` or the session cookie.
fn presented_tokens(headers: &HeaderMap) -> impl Iterator<Item = &str> {
    let bearer = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(str::trim);
    let cookies = headers
        .get_all(header::COOKIE)
        .into_iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|c| c.trim().strip_prefix("trk_session="));
    bearer.into_iter().chain(cookies)
}

fn is_authenticated(state: &AppState, headers: &HeaderMap) -> bool {
    match &state.token {
        None => true,
        Some(t) => presented_tokens(headers).any(|p| ct_eq(p.as_bytes(), t.as_bytes())),
    }
}

pub async fn require_auth(State(state): State<AppState>, req: Request, next: Next) -> Response {
    if is_authenticated(&state, req.headers()) {
        next.run(req).await
    } else {
        (StatusCode::UNAUTHORIZED, Json(serde_json::json!({ "error": "unauthorized" }))).into_response()
    }
}

async fn status(State(state): State<AppState>, headers: HeaderMap) -> Json<AuthStatusResponse> {
    let authenticated = is_authenticated(&state, &headers);
    Json(AuthStatusResponse {
        auth_required: state.token.is_some(),
        authenticated,
        ai_enabled: authenticated && state.ai.enabled(),
    })
}

async fn login(State(state): State<AppState>, Json(req): Json<LoginRequest>) -> Response {
    let ok = AuthStatusResponse {
        auth_required: state.token.is_some(),
        authenticated: true,
        ai_enabled: state.ai.enabled(),
    };
    match &state.token {
        None => Json(ok).into_response(),
        Some(t) if ct_eq(req.token.as_bytes(), t.as_bytes()) => {
            let cookie = format!("{COOKIE}={t}; HttpOnly; SameSite=Lax; Path=/; Max-Age=2592000");
            ([(header::SET_COOKIE, cookie)], Json(ok)).into_response()
        }
        Some(_) => (StatusCode::UNAUTHORIZED, Json(serde_json::json!({ "error": "invalid token" })))
            .into_response(),
    }
}

async fn logout() -> impl IntoResponse {
    let cookie = format!("{COOKIE}=; HttpOnly; SameSite=Lax; Path=/; Max-Age=0");
    ([(header::SET_COOKIE, cookie)], StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderValue;

    #[test]
    fn constant_time_eq() {
        assert!(ct_eq(b"secret", b"secret"));
        assert!(!ct_eq(b"secret", b"secreT"));
        assert!(!ct_eq(b"secret", b"secret2"));
        assert!(!ct_eq(b"", b"x"));
        assert!(ct_eq(b"", b""));
    }

    #[test]
    fn reads_bearer_and_cookie() {
        let mut h = HeaderMap::new();
        h.insert(header::AUTHORIZATION, HeaderValue::from_static("Bearer abc"));
        h.insert(header::COOKIE, HeaderValue::from_static("x=1; trk_session=def; y=2"));
        assert_eq!(presented_tokens(&h).collect::<Vec<_>>(), ["abc", "def"]);
    }
}
