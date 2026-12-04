//! Thin blocking HTTP client for the tracker API.

use reqwest::{blocking, Method};
use serde::{de::DeserializeOwned, Serialize};
use std::fmt;

/// A single-line CLI error, optionally carrying the HTTP status that caused it.
#[derive(Debug)]
pub struct Error {
    pub status: Option<u16>,
    pub msg: String,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.msg)
    }
}

impl From<String> for Error {
    fn from(msg: String) -> Self {
        Error { status: None, msg }
    }
}

impl From<&str> for Error {
    fn from(msg: &str) -> Self {
        msg.to_string().into()
    }
}

pub type Result<T> = std::result::Result<T, Error>;

/// `HTTP <code>: <error>` using the server's JSON `error` field when present.
pub fn error_message(status: u16, body: &str) -> String {
    let detail = serde_json::from_str::<serde_json::Value>(body)
        .ok()
        .and_then(|v| v.get("error")?.as_str().map(str::to_string))
        .unwrap_or_else(|| body.trim().to_string());
    let detail = detail.lines().next().unwrap_or("").trim();
    if detail.is_empty() {
        format!("HTTP {status}")
    } else {
        format!("HTTP {status}: {detail}")
    }
}

pub struct Client {
    base: String,
    token: Option<String>,
    http: blocking::Client,
}

impl Client {
    pub fn new(url: &str, token: Option<String>) -> Self {
        Client {
            base: url.trim_end_matches('/').to_string(),
            token: token.filter(|t| !t.is_empty()),
            http: blocking::Client::new(),
        }
    }

    pub fn request(&self, method: Method, path: &str) -> blocking::RequestBuilder {
        let rb = self.http.request(method, format!("{}/api{path}", self.base));
        match &self.token {
            Some(t) => rb.bearer_auth(t),
            None => rb,
        }
    }

    /// Sends the request and returns the body text; non-2xx becomes an `Error`.
    pub fn send(&self, rb: blocking::RequestBuilder) -> Result<String> {
        let resp = rb.send().map_err(|e| Error::from(chain(&e)))?;
        let status = resp.status();
        let body = resp.text().map_err(|e| Error::from(chain(&e)))?;
        if !status.is_success() {
            return Err(Error { status: Some(status.as_u16()), msg: error_message(status.as_u16(), &body) });
        }
        Ok(body)
    }

    pub fn get_text(&self, path: &str, query: &[(&str, &str)]) -> Result<String> {
        self.send(self.request(Method::GET, path).query(query))
    }

    /// Returns `(raw body, parsed value)` so callers can print raw JSON with `--json`.
    pub fn call<T: DeserializeOwned>(
        &self,
        method: Method,
        path: &str,
        body: Option<&impl Serialize>,
        query: &[(&str, &str)],
    ) -> Result<(String, T)> {
        let mut rb = self.request(method, path).query(query);
        if let Some(b) = body {
            rb = rb.json(b);
        }
        let raw = self.send(rb)?;
        let parsed = serde_json::from_str(&raw).map_err(|e| format!("bad response from server: {e}"))?;
        Ok((raw, parsed))
    }

    pub fn delete(&self, path: &str) -> Result<()> {
        self.send(self.request(Method::DELETE, path)).map(|_| ())
    }
}

/// Flattens an error and its sources into one line.
fn chain(e: &dyn std::error::Error) -> String {
    let mut s = e.to_string();
    let mut src = e.source();
    while let Some(inner) = src {
        let msg = inner.to_string();
        if !s.contains(&msg) {
            s.push_str(": ");
            s.push_str(&msg);
        }
        src = inner.source();
    }
    s.replace('\n', " ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_json_error_field() {
        assert_eq!(error_message(404, r#"{"error":"not found"}"#), "HTTP 404: not found");
        assert_eq!(error_message(502, "bad gateway\nmore"), "HTTP 502: bad gateway");
        assert_eq!(error_message(500, ""), "HTTP 500");
    }

    #[test]
    fn strips_trailing_slash() {
        let c = Client::new("http://x:8080//", Some(String::new()));
        assert_eq!(c.base, "http://x:8080");
        assert!(c.token.is_none());
    }
}
