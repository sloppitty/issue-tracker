//! Token-lean plain-text renderers.

use shared::{DraftProposal, ItemDto, ProjectDto};
use std::fmt::Write;

/// `#<id> [<status> <pri> <type>] <title>[ -> #parent][ [rel #to]...]`
pub fn item_line(i: &ItemDto) -> String {
    let mut s = format!("#{} [{} {} {}] {}", i.id, i.status, i.priority, i.item_type, i.title);
    if let Some(p) = i.parent_id {
        let _ = write!(s, " -> #{p}");
    }
    for l in &i.links {
        let _ = write!(s, " [{} #{}]", l.relation, l.to_id);
    }
    s
}

pub fn item_detail(i: &ItemDto) -> String {
    let mut s = format!("#{} [{} {} {}] {}\n", i.id, i.status, i.priority, i.item_type, i.title);
    let _ = write!(s, "proj: {} agent: {}", i.project_slug, i.agent);
    if !i.machine.is_empty() {
        let _ = write!(s, " machine: {}", i.machine);
    }
    if !i.model.is_empty() {
        let _ = write!(s, " model: {}", i.model);
    }
    s.push('\n');
    if let Some(p) = i.parent_id {
        let _ = writeln!(s, "parent: #{p}");
    }
    if !i.links.is_empty() {
        let links: Vec<String> = i.links.iter().map(|l| format!("{} #{}", l.relation, l.to_id)).collect();
        let _ = writeln!(s, "links: {}", links.join(", "));
    }
    if !i.pr_urls.is_empty() {
        let _ = writeln!(s, "prs: {}", i.pr_urls.join(" "));
    }
    match (&i.released_in, i.on_main()) {
        (Some(tag), _) => {
            let _ = writeln!(s, "released in: {tag}");
        }
        (None, true) => s.push_str("released in: main (unreleased)\n"),
        _ => {}
    }
    if !i.body.trim().is_empty() {
        s.push_str("body:\n");
        for line in i.body.trim_end().lines() {
            let _ = writeln!(s, "  {line}");
        }
    }
    if !i.events.is_empty() {
        s.push_str("events:\n");
        for e in &i.events {
            let who = match (e.model.as_str(), e.machine.as_str()) {
                ("", "") => e.actor.clone(),
                (m, "") => format!("{} ({m})", e.actor),
                ("", h) => format!("{} (@{h})", e.actor),
                (m, h) => format!("{} ({m}@{h})", e.actor),
            };
            let _ = writeln!(s, "  {} {who}: {}", e.created_at.format("%Y-%m-%d %H:%M"), e.body);
        }
    }
    s
}

/// `<slug> <version> wip:<n> bugs:<n> <pct>%[ focus: ...]`
pub fn project_line(p: &ProjectDto) -> String {
    let mut s = format!(
        "{} {} wip:{} bugs:{} {}%",
        p.slug, p.version, p.stats.wip, p.stats.open_bugs, p.stats.pct
    );
    if !p.focus.is_empty() {
        let _ = write!(s, " focus: {}", p.focus);
    }
    s
}

/// `<n>. [<status> <pri> <type>] <title>[ -> #parent]`
pub fn proposal_line(n: usize, p: &DraftProposal) -> String {
    let mut s = format!("{n}. [{} {} {}] {}", p.status, p.priority, p.item_type, p.title);
    if let Some(parent) = p.parent_id {
        let _ = write!(s, " -> #{parent}");
    }
    s
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use serde_json::json;

    pub fn item(id: i64, status: &str) -> ItemDto {
        serde_json::from_value(json!({
            "id": id, "project_slug": "demo", "item_type": "task", "status": status,
            "priority": "p2", "parent_id": null, "title": format!("item {id}"), "body": "",
            "agent": "bot", "created_at": "2026-11-13T10:05:00Z", "updated_at": "2026-11-13T10:05:00Z",
            "links": [], "events": []
        }))
        .unwrap()
    }

    pub fn project(slug: &str, repo: &str) -> ProjectDto {
        serde_json::from_value(json!({
            "slug": slug, "name": slug, "repo": repo, "host": "", "version": "v0.1.0",
            "next_version": "v0.2.0", "focus": "", "summary": "",
            "created_at": "2026-11-13T10:05:00Z", "updated_at": "2026-11-13T10:05:00Z",
            "stats": {"total": 4, "done": 1, "wip": 2, "blocked": 0, "open_bugs": 1, "pct": 25, "approx_brief_tokens": 10}
        }))
        .unwrap()
    }

    #[test]
    fn formats_item_line() {
        let mut i = item(5, "wip");
        assert_eq!(item_line(&i), "#5 [wip p2 task] item 5");
        i.parent_id = Some(2);
        i.links = vec![shared::ItemLinkDto { to_id: 9, relation: "blocks".into() }];
        assert_eq!(item_line(&i), "#5 [wip p2 task] item 5 -> #2 [blocks #9]");
    }

    #[test]
    fn formats_item_detail() {
        let mut i = item(5, "todo");
        i.parent_id = Some(2);
        i.machine = "vps-1".into();
        i.model = "claude-opus-4".into();
        i.body = "line one\nline two\n".into();
        i.links = vec![
            shared::ItemLinkDto { to_id: 9, relation: "blocks".into() },
            shared::ItemLinkDto { to_id: 10, relation: "relates".into() },
        ];
        i.events = vec![
            serde_json::from_value(json!({
                "id": 1, "item_id": 5, "actor": "bot", "machine": "vps-1", "model": "claude-opus-4",
                "body": "created task", "created_at": "2026-11-13T10:05:00Z"
            }))
            .unwrap(),
            serde_json::from_value(json!({
                "id": 2, "item_id": 5, "actor": "bot", "body": "legacy note",
                "created_at": "2026-11-13T10:06:00Z"
            }))
            .unwrap(),
        ];
        assert_eq!(
            item_detail(&i),
            "#5 [todo p2 task] item 5\nproj: demo agent: bot machine: vps-1 model: claude-opus-4\n\
             parent: #2\nlinks: blocks #9, relates #10\n\
             body:\n  line one\n  line two\nevents:\n  2026-11-13 10:05 bot (claude-opus-4@vps-1): created task\n\
             \x20 2026-11-13 10:06 bot: legacy note\n"
        );
    }

    #[test]
    fn formats_project_line() {
        let mut p = project("demo", "");
        assert_eq!(project_line(&p), "demo v0.1.0 wip:2 bugs:1 25%");
        p.focus = "ship auth".into();
        assert_eq!(project_line(&p), "demo v0.1.0 wip:2 bugs:1 25% focus: ship auth");
    }

    #[test]
    fn formats_proposal_line() {
        let p = DraftProposal {
            item_type: "bug".into(),
            status: "todo".into(),
            priority: "p1".into(),
            parent_id: Some(3),
            title: "fix login".into(),
            body: String::new(),
        };
        assert_eq!(proposal_line(1, &p), "1. [todo p1 bug] fix login -> #3");
    }
}
