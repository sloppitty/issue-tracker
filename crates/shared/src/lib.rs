//! DTOs and pure helpers shared between the tracker server and its clients.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::fmt::Write;

// ---------- responses ----------

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ProjectStats {
    pub total: i64,
    pub done: i64,
    pub wip: i64,
    pub blocked: i64,
    /// Subset of `wip` waiting on a merge.
    #[serde(default)]
    pub review: i64,
    /// Items closed as done in the last [`RECENT_HOURS`].
    #[serde(default)]
    pub done_recent: i64,
    pub open_bugs: i64,
    pub pct: i64,
    pub approx_brief_tokens: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectDto {
    pub slug: String,
    pub name: String,
    pub repo: String,
    pub host: String,
    pub version: String,
    pub next_version: String,
    pub focus: String,
    pub summary: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub stats: ProjectStats,
    /// Last time any item changed or got a note (summary refreshes don't count).
    #[serde(default = "Utc::now")]
    pub last_activity: DateTime<Utc>,
    /// Title of the item behind `last_activity`, empty if there are no items.
    #[serde(default)]
    pub last_item: String,
}

/// How long a project with nothing in flight stays "recent" before it counts as settled.
pub const RECENT_HOURS: i64 = 72;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ItemLinkDto {
    pub to_id: i64,
    pub relation: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EventDto {
    pub id: i64,
    pub item_id: i64,
    pub actor: String,
    #[serde(default)]
    pub machine: String,
    #[serde(default)]
    pub model: String,
    pub body: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ItemDto {
    pub id: i64,
    pub project_slug: String,
    pub item_type: String,
    pub status: String,
    pub priority: String,
    pub parent_id: Option<i64>,
    pub title: String,
    pub body: String,
    pub agent: String,
    #[serde(default)]
    pub machine: String,
    #[serde(default)]
    pub model: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub links: Vec<ItemLinkDto>,
    pub events: Vec<EventDto>,
    /// Pull requests that deliver this item; the server closes it once all are merged.
    #[serde(default)]
    pub pr_urls: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BriefResponse {
    pub project_slug: String,
    pub text: String,
    pub approx_tokens: i64,
    pub typical_json_tokens: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DraftProposal {
    pub item_type: String,
    pub status: String,
    pub priority: String,
    pub parent_id: Option<i64>,
    pub title: String,
    pub body: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DraftResponse {
    pub proposals: Vec<DraftProposal>,
    pub ai_used: bool,
    pub warning: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SummaryRefreshResponse {
    pub project: ProjectDto,
    pub ai_used: bool,
    pub warning: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuthStatusResponse {
    pub auth_required: bool,
    pub authenticated: bool,
    /// Server has an AI endpoint configured. Only reported to authenticated callers.
    #[serde(default)]
    pub ai_enabled: bool,
}

// ---------- requests ----------

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CreateProject {
    pub slug: String,
    pub name: Option<String>,
    pub repo: Option<String>,
    pub host: Option<String>,
    pub version: Option<String>,
    pub next_version: Option<String>,
    pub focus: Option<String>,
    pub summary: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UpdateProject {
    pub name: Option<String>,
    pub repo: Option<String>,
    pub host: Option<String>,
    pub version: Option<String>,
    pub next_version: Option<String>,
    pub focus: Option<String>,
    pub summary: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CreateItem {
    pub item_type: String,
    pub status: Option<String>,
    pub priority: Option<String>,
    pub parent_id: Option<i64>,
    pub title: String,
    pub body: Option<String>,
    pub agent: Option<String>,
    pub machine: Option<String>,
    pub model: Option<String>,
    #[serde(default)]
    pub links: Vec<ItemLinkDto>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UpdateItem {
    pub item_type: Option<String>,
    pub status: Option<String>,
    pub priority: Option<String>,
    pub parent_id: Option<i64>,
    #[serde(default)]
    pub clear_parent: bool,
    pub title: Option<String>,
    pub body: Option<String>,
    pub agent: Option<String>,
    pub machine: Option<String>,
    pub model: Option<String>,
    pub note: Option<String>,
    /// Replaces the item's PR list.
    pub pr_urls: Option<Vec<String>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PromoteItem {
    pub title: Option<String>,
    pub body: Option<String>,
    pub priority: Option<String>,
    pub agent: Option<String>,
    pub machine: Option<String>,
    pub model: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateEvent {
    pub body: String,
    pub actor: Option<String>,
    pub machine: Option<String>,
    pub model: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoginRequest {
    pub token: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DraftRequest {
    pub raw_text: String,
}

// ---------- helpers ----------

/// Canonicalizes git remotes so ssh/https/scp forms compare equal: `github.com/ops/repo`.
pub fn normalize_repo_url(raw: &str) -> String {
    let mut s = raw.trim();
    if let Some(i) = s.find("://") {
        s = &s[i + 3..];
    }
    // Drop `user@` only when it precedes the path.
    if let Some(at) = s.find('@') {
        if at < s.find('/').unwrap_or(s.len()) {
            s = &s[at + 1..];
        }
    }
    let s = s.trim_end_matches('/');
    let s = s.strip_suffix(".git").unwrap_or(s).trim_end_matches('/');

    let Some(sep) = s.find(['/', ':']) else {
        return s.to_ascii_lowercase();
    };
    let host = s[..sep].to_ascii_lowercase();
    let mut path = &s[sep + 1..];
    if s.as_bytes()[sep] == b':' {
        // `host:22/path` (port) vs `host:path` (scp-style).
        if let Some((port, rest)) = path.split_once('/') {
            if !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) {
                path = rest;
            }
        }
    }
    format!("{host}/{}", path.trim_matches('/'))
}

/// Parses `v1.2.3` / `1.2` into numeric parts; ignores any `-pre`/`+build` suffix.
fn version_parts(v: &str) -> Option<Vec<u64>> {
    let core = v.trim().trim_start_matches(['v', 'V']);
    let core = core.split(['-', '+']).next()?;
    let parts = core.split('.').map(|p| p.parse().ok()).collect::<Option<Vec<u64>>>()?;
    (parts.len() >= 2).then_some(parts)
}

/// `v0.13.2` -> `v0.14.0`, keeping the `v` prefix if present. None if not semver-ish.
pub fn bump_minor(v: &str) -> Option<String> {
    let p = version_parts(v)?;
    let prefix = if v.trim().starts_with(['v', 'V']) { "v" } else { "" };
    Some(format!("{prefix}{}.{}.0", p[0], p[1] + 1))
}

/// The next version to store after `version` is set without an explicit next:
/// keep `current_next` if it's still ahead, otherwise `version` +1 minor.
pub fn default_next_version(version: &str, current_next: Option<&str>) -> Option<String> {
    let cur = version_parts(version)?;
    match current_next.and_then(version_parts) {
        Some(next) if next > cur => None,
        _ => bump_minor(version),
    }
}

/// `done` and `discarded` items are closed: no longer open work.
pub fn is_closed(status: &str) -> bool {
    matches!(status, "done" | "discarded")
}

/// A GitHub pull request URL split into `(owner, repo, number)`.
pub fn parse_github_pr(url: &str) -> Option<(&str, &str, u64)> {
    let rest = url.trim().strip_prefix("https://")?.strip_prefix("github.com/")?;
    let mut parts = rest.split(['/', '#', '?']);
    let (owner, repo) = (parts.next()?, parts.next()?);
    (parts.next()? == "pull").then_some(())?;
    let n = parts.next()?.parse().ok()?;
    (!owner.is_empty() && !repo.is_empty()).then_some((owner, repo, n))
}

/// Every GitHub PR URL in free text, canonicalized (no trailing `/files`, query, etc.).
pub fn find_github_prs(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for word in text.split(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '(' | ')' | '"' | '\'')) {
        if let Some((o, r, n)) = parse_github_pr(word) {
            let url = format!("https://github.com/{o}/{r}/pull/{n}");
            if !out.contains(&url) {
                out.push(url);
            }
        }
    }
    out
}

/// Rough token count (~4 bytes per token).
pub fn estimate_tokens(text: &str) -> i64 {
    (text.len() as i64 / 4).max(1)
}

/// Item counts for a project. Goals and ideas do not count toward progress.
/// `approx_brief_tokens` is left at 0 for the caller to fill.
pub fn project_stats(items: &[ItemDto]) -> ProjectStats {
    let mut s = ProjectStats::default();
    // Ideas aren't committed work; discarded work never shipped. Neither counts.
    for it in items.iter().filter(|i| !matches!(i.item_type.as_str(), "goal" | "idea") && i.status != "discarded") {
        s.total += 1;
        match it.status.as_str() {
            "done" => s.done += 1,
            // Awaiting merge is still in-flight work.
            "wip" => s.wip += 1,
            "review" => {
                s.wip += 1;
                s.review += 1;
            }
            "blocked" => s.blocked += 1,
            _ => {}
        }
        if it.item_type == "bug" && !is_closed(&it.status) {
            s.open_bugs += 1;
        }
    }
    if s.total > 0 {
        s.pct = s.done * 100 / s.total;
    }
    s
}

/// Ultra-compact plain-text project brief for LLM context windows.
pub fn format_brief(project: &ProjectDto, items: &[ItemDto]) -> String {
    let mut sorted: Vec<&ItemDto> = items.iter().collect();
    sorted.sort_by(|a, b| a.priority.cmp(&b.priority).then(a.id.cmp(&b.id)));

    let mut out = format!(
        "proj: {} {} -> {}\n",
        project.slug, project.version, project.next_version
    );
    if !project.focus.is_empty() {
        let _ = writeln!(out, "focus: {}", project.focus);
    }
    if !project.summary.is_empty() {
        let _ = writeln!(out, "summary: {}", project.summary);
    }

    let mut section = |name: &str, rows: Vec<String>| {
        if !rows.is_empty() {
            let _ = writeln!(out, "{name}:");
            for r in rows {
                let _ = writeln!(out, "  {r}");
            }
        }
    };
    let typed = |i: &&ItemDto| format!("#{} [{} {}] {}", i.id, i.priority, i.item_type, i.title);
    let with_status = |st: &str| -> Vec<String> {
        sorted.iter().filter(|i| i.status == st).map(typed).collect()
    };

    section("blocked", with_status("blocked"));
    section("wip", with_status("wip"));
    // Finished but not on main yet: `trk done` these once merged.
    section("review", with_status("review"));
    // Blocked/wip bugs are already listed above.
    section(
        "bugs",
        sorted
            .iter()
            .filter(|i| i.item_type == "bug" && i.status == "todo")
            .map(|i| {
                let mut row = format!("#{} [{}] {}", i.id, i.priority, i.title);
                if let Some(p) = i.parent_id {
                    let _ = write!(row, " -> #{p}");
                }
                row
            })
            .collect(),
    );
    section(
        "next",
        sorted
            .iter()
            .filter(|i| i.status == "todo" && !matches!(i.item_type.as_str(), "bug" | "goal" | "idea"))
            .take(5)
            .map(typed)
            .collect(),
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bumps_minor_versions() {
        assert_eq!(bump_minor("v0.13.0").as_deref(), Some("v0.14.0"));
        assert_eq!(bump_minor("1.2.3").as_deref(), Some("1.3.0"));
        assert_eq!(bump_minor("v2.0").as_deref(), Some("v2.1.0"));
        assert_eq!(bump_minor("v1.0.0-rc.1").as_deref(), Some("v1.1.0"));
        assert_eq!(bump_minor("latest"), None);

        // Stale next gets bumped; a next that's still ahead is kept.
        assert_eq!(default_next_version("v0.13.0", Some("v0.2.0")).as_deref(), Some("v0.14.0"));
        assert_eq!(default_next_version("v0.2.0", Some("v0.2.0")).as_deref(), Some("v0.3.0"));
        assert_eq!(default_next_version("v0.1.1", Some("v0.2.0")), None);
        assert_eq!(default_next_version("v0.5.0", Some("v1.0.0")), None);
        assert_eq!(default_next_version("v0.1.0", None).as_deref(), Some("v0.2.0"));
        assert_eq!(default_next_version("v0.1.0", Some("next")).as_deref(), Some("v0.2.0"));
        assert_eq!(default_next_version("nightly", Some("v0.2.0")), None);
    }

    #[test]
    fn normalizes_repo_urls() {
        let want = "github.com/ops/repo";
        for raw in [
            "git@github.com:ops/repo.git",
            "ssh://git@github.com:22/ops/repo.git",
            "https://github.com/ops/repo.git",
            "https://github.com/ops/repo/",
            "https://GitHub.COM/ops/repo",
            "  github.com/ops/repo.git/ ",
            "http://user:pw@github.com/ops/repo",
            "github.com/ops/repo",
        ] {
            assert_eq!(normalize_repo_url(raw), want, "input: {raw}");
        }
        assert_eq!(normalize_repo_url(""), "");
    }

    fn item(id: i64, ty: &str, status: &str, prio: &str, parent: Option<i64>) -> ItemDto {
        ItemDto {
            id,
            project_slug: "demo".into(),
            item_type: ty.into(),
            status: status.into(),
            priority: prio.into(),
            parent_id: parent,
            title: format!("item {id}"),
            body: String::new(),
            agent: "human".into(),
            machine: String::new(),
            model: String::new(),
            created_at: Utc::now(),
            updated_at: Utc::now(),
            links: vec![],
            events: vec![],
            pr_urls: vec![],
        }
    }

    fn project(focus: &str) -> ProjectDto {
        ProjectDto {
            slug: "demo".into(),
            name: "Demo".into(),
            repo: String::new(),
            host: String::new(),
            version: "v0.1.0".into(),
            next_version: "v0.2.0".into(),
            focus: focus.into(),
            summary: String::new(),
            created_at: Utc::now(),
            updated_at: Utc::now(),
            stats: ProjectStats::default(),
            last_activity: Utc::now(),
            last_item: String::new(),
        }
    }

    #[test]
    fn formats_compact_brief() {
        let items = vec![
            item(1, "goal", "wip", "p1", None),
            item(2, "feature", "todo", "p3", Some(1)),
            item(3, "task", "blocked", "p2", Some(2)),
            item(4, "bug", "todo", "p1", Some(2)),
            item(5, "task", "todo", "p1", None),
            item(6, "task", "done", "p1", None),
            item(7, "goal", "todo", "p1", None),
            item(8, "feature", "review", "p2", None),
            item(9, "idea", "todo", "p1", None),
            item(10, "idea", "wip", "p2", None),
            item(11, "idea", "blocked", "p1", None),
        ];
        let brief = format_brief(&project("ship auth"), &items);
        assert_eq!(
            brief,
            "proj: demo v0.1.0 -> v0.2.0\n\
             focus: ship auth\n\
             blocked:\n  #11 [p1 idea] item 11\n  #3 [p2 task] item 3\n\
             wip:\n  #1 [p1 goal] item 1\n  #10 [p2 idea] item 10\n\
             review:\n  #8 [p2 feature] item 8\n\
             bugs:\n  #4 [p1] item 4 -> #2\n\
             next:\n  #5 [p1 task] item 5\n  #2 [p3 feature] item 2\n"
        );
    }

    #[test]
    fn brief_omits_empty_sections() {
        assert_eq!(format_brief(&project(""), &[]), "proj: demo v0.1.0 -> v0.2.0\n");
    }

    #[test]
    fn next_is_capped_at_five() {
        let items: Vec<_> = (1..=8).map(|i| item(i, "task", "todo", "p2", None)).collect();
        let brief = format_brief(&project(""), &items);
        assert_eq!(brief.lines().filter(|l| l.starts_with("  #")).count(), 5);
    }

    #[test]
    fn stats_exclude_goals_and_ideas() {
        let items = vec![
            item(1, "goal", "done", "p1", None),
            item(2, "task", "done", "p2", None),
            item(3, "task", "wip", "p2", None),
            item(4, "bug", "blocked", "p1", None),
            item(5, "bug", "done", "p1", None),
            item(6, "feature", "review", "p2", None),
            item(7, "idea", "todo", "p2", None),
            item(8, "idea", "wip", "p1", None),
            item(9, "idea", "done", "p2", None),
            item(10, "bug", "discarded", "p1", None),
        ];
        let s = project_stats(&items);
        assert_eq!((s.total, s.done, s.wip, s.blocked, s.open_bugs, s.pct), (5, 2, 2, 1, 1, 40));
        assert_eq!(s.review, 1);
    }

    #[test]
    fn finds_github_prs() {
        assert_eq!(parse_github_pr("https://github.com/o/r/pull/52"), Some(("o", "r", 52)));
        assert_eq!(parse_github_pr("https://github.com/o/r/pull/52/files?x=1"), Some(("o", "r", 52)));
        assert_eq!(parse_github_pr("https://github.com/o/r/issues/52"), None);
        assert_eq!(parse_github_pr("https://gitlab.com/o/r/pull/52"), None);
        assert_eq!(
            find_github_prs("see (https://github.com/o/r/pull/1) and https://github.com/o/r/pull/2/files, https://github.com/o/r/pull/1"),
            vec!["https://github.com/o/r/pull/1", "https://github.com/o/r/pull/2"]
        );
    }

    #[test]
    fn estimates_tokens() {
        assert_eq!(estimate_tokens(""), 1);
        assert_eq!(estimate_tokens(&"x".repeat(40)), 10);
    }
}
