//! Minimal OpenAI-compatible chat client plus deterministic fallbacks.

use serde_json::{json, Value};
use shared::{DraftProposal, ProjectDto};
use std::{sync::RwLock, time::Duration};

/// Everything the AI client reads per request. Swapped in place when settings change.
#[derive(Clone, Debug, PartialEq)]
pub struct AiConfig {
    pub enabled: bool,
    pub base_url: Option<String>,
    pub model: String,
    pub api_key: Option<String>,
    pub temperature: f64,
    pub timeout: Duration,
    /// Quiet period after a change before the project summary is regenerated.
    pub summary_delay: Duration,
}

pub struct AiClient {
    cfg: RwLock<AiConfig>,
    http: reqwest::Client,
}

impl AiClient {
    pub fn new(cfg: AiConfig) -> Self {
        Self { cfg: RwLock::new(normalize(cfg)), http: reqwest::Client::new() }
    }

    pub fn config(&self) -> AiConfig {
        self.cfg.read().unwrap().clone()
    }

    pub fn set(&self, cfg: AiConfig) {
        *self.cfg.write().unwrap() = normalize(cfg);
    }

    pub fn enabled(&self) -> bool {
        let c = self.cfg.read().unwrap();
        c.enabled && c.base_url.is_some()
    }

    pub fn summary_delay(&self) -> Duration {
        self.cfg.read().unwrap().summary_delay
    }

    /// Single-turn chat completion; returns the assistant message content.
    pub async fn chat(&self, system: &str, user: &str) -> Result<String, String> {
        let cfg = self.config();
        if !cfg.enabled {
            return Err("AI is turned off in settings".into());
        }
        self.chat_with(&cfg, system, user).await
    }

    /// Like [`chat`](Self::chat) but against `cfg`, so settings can be tested before saving.
    pub async fn chat_with(&self, cfg: &AiConfig, system: &str, user: &str) -> Result<String, String> {
        let cfg = normalize(cfg.clone());
        let base = cfg.base_url.as_deref().ok_or("AI base URL not configured")?;
        let mut req = self.http.post(format!("{base}/chat/completions")).timeout(cfg.timeout).json(&json!({
            "model": cfg.model,
            "temperature": cfg.temperature,
            "messages": [
                { "role": "system", "content": system },
                { "role": "user", "content": user },
            ],
        }));
        if let Some(key) = &cfg.api_key {
            req = req.bearer_auth(key);
        }
        let res = req.send().await.map_err(|e| format!("AI request failed: {e}"))?;
        if !res.status().is_success() {
            return Err(format!("AI returned HTTP {}", res.status()));
        }
        let body: Value = res.json().await.map_err(|e| format!("AI response invalid: {e}"))?;
        body["choices"][0]["message"]["content"]
            .as_str()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .ok_or_else(|| "AI response had no content".into())
    }

    /// Model ids the endpoint lists at `GET {base}/models` (OpenAI, Ollama, LM Studio, vLLM...).
    pub async fn models(&self, cfg: &AiConfig) -> Result<Vec<String>, String> {
        let cfg = normalize(cfg.clone());
        let base = cfg.base_url.as_deref().ok_or("AI base URL not configured")?;
        let mut req = self.http.get(format!("{base}/models")).timeout(Duration::from_secs(15));
        if let Some(key) = &cfg.api_key {
            req = req.bearer_auth(key);
        }
        let res = req.send().await.map_err(|e| format!("AI request failed: {e}"))?;
        if !res.status().is_success() {
            return Err(format!("AI returned HTTP {}", res.status()));
        }
        let body: Value = res.json().await.map_err(|e| format!("AI response invalid: {e}"))?;
        let mut ids: Vec<String> = body["data"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|m| m["id"].as_str().map(String::from))
            .collect();
        ids.sort();
        Ok(ids)
    }
}

/// Trims the trailing slash and treats blank strings as unset.
fn normalize(mut cfg: AiConfig) -> AiConfig {
    cfg.base_url = cfg.base_url.map(|u| u.trim().trim_end_matches('/').to_string()).filter(|u| !u.is_empty());
    cfg.api_key = cfg.api_key.map(|k| k.trim().to_string()).filter(|k| !k.is_empty());
    cfg
}

pub const SUMMARY_PROMPT: &str = "You summarize software project status for engineers and LLM agents. \
Reply with exactly 2-3 plain sentences: current state, what is in progress or blocked, and what is next. \
No markdown, no lists, no preamble.";

pub const DRAFT_PROMPT: &str = "You convert rough notes into tracker items. Reply with ONLY a JSON array, no prose, no code fences. \
Each element: {\"item_type\": \"goal|idea|feature|task|bug\", \"status\": \"todo\", \"priority\": \"p1|p2|p3\", \
\"parent_id\": <id of an existing goal/feature/idea or null>, \"title\": \"short imperative title\", \"body\": \"details or empty string\"}.";

/// Deterministic 2-3 sentence summary from project stats.
pub fn fallback_summary(p: &ProjectDto) -> String {
    let s = &p.stats;
    let mut out = format!("{} is at {}.", p.name, p.version);
    if s.total == 0 {
        out.push_str(" No work items are tracked yet.");
    } else {
        out.push_str(&format!(
            " {} of {} items done ({}%), {} in progress, {} blocked, {} open bugs.",
            s.done, s.total, s.pct, s.wip, s.blocked, s.open_bugs
        ));
    }
    if !p.focus.is_empty() {
        out.push_str(&format!(" Current focus: {}.", p.focus.trim_end_matches('.')));
    }
    out
}

/// Parses the model's reply into proposals, sanitizing enum fields and parent ids.
pub fn parse_draft_json(reply: &str, valid_parents: &[i64]) -> Option<Vec<DraftProposal>> {
    let start = reply.find('[')?;
    let end = reply.rfind(']')?;
    let raw: Vec<Value> = serde_json::from_str(reply.get(start..=end)?).ok()?;
    let pick = |v: &Value, allowed: &[&str], default: &str| {
        v.as_str()
            .map(str::to_ascii_lowercase)
            .filter(|s| allowed.contains(&s.as_str()))
            .unwrap_or_else(|| default.to_string())
    };
    let out: Vec<DraftProposal> = raw
        .iter()
        .filter_map(|v| {
            let title = v["title"].as_str()?.trim();
            (!title.is_empty()).then(|| DraftProposal {
                item_type: pick(&v["item_type"], &["goal", "idea", "feature", "task", "bug"], "task"),
                status: pick(&v["status"], &["todo", "wip", "review", "blocked", "done"], "todo"),
                priority: pick(&v["priority"], &["p1", "p2", "p3"], "p2"),
                parent_id: v["parent_id"].as_i64().filter(|id| valid_parents.contains(id)),
                title: title.to_string(),
                body: v["body"].as_str().unwrap_or("").trim().to_string(),
            })
        })
        .collect();
    (!out.is_empty()).then_some(out)
}

/// Line-based heuristic: one proposal per non-empty line, typed by keywords.
pub fn heuristic_draft(raw: &str) -> Vec<DraftProposal> {
    raw.lines()
        .map(|l| {
            l.trim()
                .trim_start_matches(|c: char| matches!(c, '-' | '*' | '+' | '•' | '#') || c.is_whitespace())
                .trim_start_matches("[ ]")
                .trim_start_matches("[x]")
                .trim()
        })
        .map(|l| {
            // Strip "1." / "2)" numbering.
            let digits = l.len() - l.trim_start_matches(|c: char| c.is_ascii_digit()).len();
            match l[digits..].strip_prefix(['.', ')']) {
                Some(rest) if digits > 0 => rest.trim(),
                _ => l,
            }
        })
        .filter(|l| !l.is_empty())
        .map(|line| {
            let lower = line.to_lowercase();
            let words: Vec<&str> = lower.split(|c: char| !c.is_alphanumeric()).collect();
            let has = |keys: &[&str]| words.iter().any(|w| keys.contains(w));

            let (item_type, status, mut priority) =
                if has(&["bug", "fix", "crash", "crashes", "broken", "error", "regression"]) {
                    ("bug", "todo", "p1")
                } else if has(&["idea", "later", "maybe", "someday"]) {
                    ("idea", "todo", "p3")
                } else if has(&["goal", "milestone", "epic"]) {
                    ("goal", "todo", "p2")
                } else if has(&["feature", "add", "support", "implement"]) {
                    ("feature", "todo", "p2")
                } else {
                    ("task", "todo", "p2")
                };
            if has(&["urgent", "asap", "critical", "p1"]) {
                priority = "p1";
            }
            let title: String = line.chars().take(120).collect();
            DraftProposal {
                item_type: item_type.into(),
                status: status.into(),
                priority: priority.into(),
                parent_id: None,
                body: if title.len() < line.len() { line.to_string() } else { String::new() },
                title,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use shared::ProjectStats;

    fn kinds(v: &[DraftProposal]) -> Vec<(&str, &str, &str, &str)> {
        v.iter()
            .map(|p| (p.item_type.as_str(), p.status.as_str(), p.priority.as_str(), p.title.as_str()))
            .collect()
    }

    #[test]
    fn heuristic_parser_classifies_lines() {
        let got = heuristic_draft(
            "- Login crashes on empty password\n\n* idea: dark mode later\n1. add CSV export\n  [ ] write docs ASAP\nprefix handling\n",
        );
        assert_eq!(
            kinds(&got),
            [
                ("bug", "todo", "p1", "Login crashes on empty password"),
                ("idea", "todo", "p3", "idea: dark mode later"),
                ("feature", "todo", "p2", "add CSV export"),
                ("task", "todo", "p1", "write docs ASAP"),
                ("task", "todo", "p2", "prefix handling"),
            ]
        );
        assert!(heuristic_draft("  \n\n").is_empty());
    }

    #[test]
    fn parses_and_sanitizes_ai_json() {
        let reply = "```json\n[{\"item_type\":\"BUG\",\"status\":\"weird\",\"priority\":\"p1\",\"parent_id\":7,\"title\":\" Fix it \",\"body\":\"x\"},\
                     {\"item_type\":\"feature\",\"parent_id\":99,\"title\":\"Feat\"},{\"item_type\":\"IDEA\",\"title\":\"Try it\"},{\"title\":\"\"}]\n```";
        let got = parse_draft_json(reply, &[7]).unwrap();
        assert_eq!(
            kinds(&got),
            [
                ("bug", "todo", "p1", "Fix it"),
                ("feature", "todo", "p2", "Feat"),
                ("idea", "todo", "p2", "Try it"),
            ]
        );
        assert_eq!(got[0].parent_id, Some(7));
        assert_eq!(got[1].parent_id, None);
        assert!(parse_draft_json("not json", &[]).is_none());
        assert!(parse_draft_json("[]", &[]).is_none());
    }

    #[test]
    fn fallback_summary_is_deterministic() {
        let mut p = ProjectDto {
            slug: "demo".into(),
            name: "Demo".into(),
            repo: String::new(),
            host: String::new(),
            version: "v0.1.0".into(),
            next_version: "v0.2.0".into(),
            focus: String::new(),
            summary: String::new(),
            created_at: Utc::now(),
            updated_at: Utc::now(),
            stats: ProjectStats::default(),
            last_activity: Utc::now(),
            last_item: String::new(),
        };
        assert_eq!(fallback_summary(&p), "Demo is at v0.1.0. No work items are tracked yet.");
        p.focus = "auth.".into();
        p.stats = ProjectStats { total: 4, done: 2, wip: 1, blocked: 1, open_bugs: 1, pct: 50, ..Default::default() };
        assert_eq!(
            fallback_summary(&p),
            "Demo is at v0.1.0. 2 of 4 items done (50%), 1 in progress, 1 blocked, 1 open bugs. Current focus: auth."
        );
    }
}
