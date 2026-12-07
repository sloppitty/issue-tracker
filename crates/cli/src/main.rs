//! `trk`: token-lean CLI for the issue tracker, aimed at LLM agents.

mod client;
mod format;
mod project;

use clap::{Args, Parser, Subcommand};
use client::{Client, Error, Result};
use format::{item_line, item_detail, project_line, proposal_line};
use project::GitInfo;
use reqwest::Method;
use serde::Serialize;
use shared::*;
use std::io::Read;

/// Release builds stamp the git tag via `TRK_VERSION`; local builds fall back to Cargo.
const VERSION: &str = match option_env!("TRK_VERSION") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};

#[derive(Parser, Debug)]
#[command(name = "trk", version = VERSION, about = "Compact issue-tracker CLI for LLM agents")]
struct Cli {
    #[command(flatten)]
    g: Global,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Args, Debug)]
struct Global {
    /// Tracker base URL
    #[arg(long, env = "TRACKER_URL", global = true)]
    url: Option<String>,
    /// Bearer token
    #[arg(long, env = "TRACKER_TOKEN", global = true, hide_env_values = true)]
    token: Option<String>,
    /// Project slug (default: auto-detect from git origin)
    #[arg(short = 'p', long, env = "TRACKER_PROJECT", global = true)]
    project: Option<String>,
    /// Actor name recorded on changes
    #[arg(long, env = "TRACKER_AGENT", default_value = "agent", global = true)]
    agent: String,
    /// Machine name recorded on changes (default: local hostname)
    #[arg(long, env = "TRACKER_MACHINE", global = true)]
    machine: Option<String>,
    /// Model name recorded on changes (required when --agent is not human)
    #[arg(long, env = "TRACKER_MODEL", global = true)]
    model: Option<String>,
    /// Print raw JSON instead of compact text
    #[arg(long, global = true)]
    json: bool,
}

#[derive(Subcommand, Debug, PartialEq)]
enum Cmd {
    /// Print the compact project brief
    Brief,
    /// List items (done/discarded hidden unless --all or --status)
    Ls {
        #[arg(long)]
        status: Option<String>,
        #[arg(long = "type")]
        item_type: Option<String>,
        #[arg(long)]
        all: bool,
        #[arg(short = 'q', long = "query")]
        query: Option<String>,
    },
    /// Show item details
    Show { id: i64 },
    /// Create an item
    Add {
        /// goal | idea | feature | task | bug
        item_type: String,
        title: String,
        /// todo | wip | review | blocked | done (default: todo)
        #[arg(long)]
        status: Option<String>,
        #[arg(long)]
        pri: Option<String>,
        #[arg(long)]
        parent: Option<i64>,
        #[arg(long)]
        blocks: Option<i64>,
        #[arg(long)]
        body: Option<String>,
    },
    /// Update an item's status (and optionally other fields)
    Set {
        id: i64,
        /// todo | wip | review (finished, not on main yet) | blocked | done | discarded
        status: String,
        note: Option<String>,
        #[arg(long)]
        pri: Option<String>,
        #[arg(long)]
        title: Option<String>,
        #[arg(long, conflicts_with = "clear_parent")]
        parent: Option<i64>,
        #[arg(long)]
        clear_parent: bool,
    },
    /// Promote an idea to a follow-up feature and mark the idea done
    Promote {
        id: i64,
        /// Optional title for the new feature (defaults to the idea's title)
        title: Option<String>,
        #[arg(long)]
        pri: Option<String>,
        #[arg(long)]
        body: Option<String>,
    },
    /// Mark an item done (only once the change is on main; use `set <id> review` before that)
    Done { id: i64, note: Option<String> },
    /// Close an item without shipping it (kept for history, unlike rm)
    Discard { id: i64, note: Option<String> },
    /// Link GitHub PRs (one, or each PR of a stack); the item turns done once all merge
    Pr {
        id: i64,
        #[arg(required_unless_present = "clear")]
        urls: Vec<String>,
        /// Remove all PR links
        #[arg(long, conflicts_with = "urls")]
        clear: bool,
    },
    /// Add a note event to an item
    Note { id: i64, text: String },
    /// Link two items (default relation: blocks)
    Link { from: i64, to: i64, #[arg(default_value = "blocks")] relation: String },
    /// Remove a link (default relation: blocks)
    Unlink { from: i64, to: i64, #[arg(default_value = "blocks")] relation: String },
    /// Delete an item
    Rm { id: i64 },
    /// Record a release: items done on main move into <tag>, and the version moves to it
    Release { tag: String },
    /// Mark a done item as shipped in <tag>, or `main` to put it back as unreleased
    Ship { id: i64, tag: String },
    /// Set project version (a newer version also records a release, like `trk release`)
    Version {
        ver: String,
        #[arg(long)]
        next: Option<String>,
    },
    /// Set (or clear) the project focus; prints it when no text given
    Focus {
        #[arg(conflicts_with = "clear")]
        text: Option<String>,
        #[arg(long)]
        clear: bool,
    },
    /// Rename the project's display name (the slug stays the same)
    Rename { name: String },
    /// Turn raw notes (arg or stdin) into item proposals
    Draft {
        text: Option<String>,
        #[arg(long)]
        save: bool,
    },
    /// List projects
    Projects,
    /// Create a project
    Init {
        slug: String,
        #[arg(long)]
        name: Option<String>,
        #[arg(long)]
        repo: Option<String>,
        #[arg(long)]
        host: Option<String>,
        #[arg(long)]
        version: Option<String>,
    },
}

const NO_BODY: Option<&()> = None;

struct Ctx {
    g: Global,
    client: Client,
}

impl Ctx {
    fn call<T: serde::de::DeserializeOwned>(
        &self,
        method: Method,
        path: &str,
        body: Option<&impl Serialize>,
        query: &[(&str, &str)],
    ) -> Result<T> {
        let (raw, v) = self.client.call(method, path, body, query)?;
        if self.g.json {
            println!("{raw}");
        }
        Ok(v)
    }

    /// Prints `line` unless `--json` already printed the response.
    fn ok(&self, line: impl AsRef<str>) {
        if !self.g.json {
            println!("{}", line.as_ref());
        }
    }

    fn slug(&self) -> Result<String> {
        if let Some(p) = self.g.project.as_deref().filter(|p| !p.is_empty()) {
            return Ok(p.to_string());
        }
        let git = GitInfo::detect();
        let (_, projects): (_, Vec<ProjectDto>) = self.client.call(Method::GET, "/projects", NO_BODY, &[])?;
        project::match_project(&projects, &git)
            .map(|p| p.slug.clone())
            .ok_or_else(|| project::unmatched_error(&git).into())
    }

    fn worker(&self) -> Result<(String, String)> {
        let machine = self
            .g
            .machine
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from)
            .or_else(project::hostname)
            .ok_or("machine is required; pass --machine or export TRACKER_MACHINE")?;
        let model = self.g.model.as_deref().map(str::trim).unwrap_or("");
        if self.g.agent != "human" && model.is_empty() {
            return Err("model is required for agents; pass --model or export TRACKER_MODEL".into());
        }
        Ok((machine, model.to_string()))
    }

    fn patch_item(&self, id: i64, mut req: UpdateItem) -> Result<ItemDto> {
        let (machine, model) = self.worker()?;
        req.agent = Some(self.g.agent.clone());
        req.machine = Some(machine);
        req.model = Some(model);
        self.call(Method::PATCH, &format!("/items/{id}"), Some(&req), &[])
    }

    fn patch_project(&self, slug: &str, req: &UpdateProject) -> Result<ProjectDto> {
        self.call(Method::PATCH, &format!("/projects/{slug}"), Some(req), &[])
    }
}

fn brief(ctx: &Ctx) -> Result<()> {
    let fmt: &[(&str, &str)] = if ctx.g.json { &[("format", "json")] } else { &[] };
    let text = match ctx.g.project.as_deref().filter(|p| !p.is_empty()) {
        Some(slug) => ctx.client.get_text(&format!("/projects/{slug}/brief"), fmt)?,
        None => {
            let git = GitInfo::detect();
            let key = git.origin.clone().or_else(|| git.folder.clone());
            let Some(key) = key else { return Err(project::unmatched_error(&git).into()) };
            let mut q = vec![("repo", key.as_str())];
            q.extend_from_slice(fmt);
            match ctx.client.get_text("/brief", &q) {
                // Server matches repo or slug==repo; retry with the folder-name fallback.
                Err(Error { status: Some(404), .. }) => {
                    let slug = ctx.slug()?;
                    ctx.client.get_text(&format!("/projects/{slug}/brief"), fmt)?
                }
                r => r?,
            }
        }
    };
    print!("{text}");
    if !text.ends_with('\n') {
        println!();
    }
    Ok(())
}

fn read_stdin() -> Result<String> {
    let mut s = String::new();
    std::io::stdin().read_to_string(&mut s).map_err(|e| format!("reading stdin: {e}"))?;
    Ok(s)
}

fn run(cli: Cli) -> Result<()> {
    let url = cli
        .g
        .url
        .clone()
        .filter(|u| !u.trim().is_empty())
        .ok_or("TRACKER_URL not set; pass --url or export TRACKER_URL")?;
    let ctx = Ctx { client: Client::new(&url, cli.g.token.clone()), g: cli.g };

    match cli.cmd {
        Cmd::Brief => brief(&ctx)?,
        Cmd::Ls { status, item_type, all, query } => {
            let slug = ctx.slug()?;
            let mut q = Vec::new();
            if let Some(s) = &status {
                q.push(("status", s.as_str()));
            }
            if let Some(t) = &item_type {
                q.push(("item_type", t.as_str()));
            }
            if let Some(s) = &query {
                q.push(("q", s.as_str()));
            }
            let items: Vec<ItemDto> = ctx.call(Method::GET, &format!("/projects/{slug}/items"), NO_BODY, &q)?;
            if !ctx.g.json {
                let show_done = all || status.is_some();
                for i in items.iter().filter(|i| show_done || !is_closed(&i.status)) {
                    println!("{}", item_line(i));
                }
            }
        }
        Cmd::Show { id } => {
            let item: ItemDto = ctx.call(Method::GET, &format!("/items/{id}"), NO_BODY, &[])?;
            if !ctx.g.json {
                print!("{}", item_detail(&item));
            }
        }
        Cmd::Add { item_type, title, status, pri, parent, blocks, body } => {
            let (machine, model) = ctx.worker()?;
            let slug = ctx.slug()?;
            let req = CreateItem {
                item_type,
                status,
                priority: pri,
                parent_id: parent,
                title,
                body,
                agent: Some(ctx.g.agent.clone()),
                machine: Some(machine),
                model: Some(model),
                links: blocks.map(|to_id| ItemLinkDto { to_id, relation: "blocks".into() }).into_iter().collect(),
            };
            let item: ItemDto = ctx.call(Method::POST, &format!("/projects/{slug}/items"), Some(&req), &[])?;
            ctx.ok(format!("ok #{}", item.id));
        }
        Cmd::Set { id, status, note, pri, title, parent, clear_parent } => {
            let req = UpdateItem {
                status: Some(status),
                note,
                priority: pri,
                title,
                parent_id: parent,
                clear_parent,
                ..Default::default()
            };
            let item = ctx.patch_item(id, req)?;
            ctx.ok(format!("ok #{} {}", item.id, item.status));
        }
        Cmd::Promote { id, title, pri, body } => {
            let (machine, model) = ctx.worker()?;
            let req = PromoteItem {
                title,
                body,
                priority: pri,
                agent: Some(ctx.g.agent.clone()),
                machine: Some(machine),
                model: Some(model),
            };
            let item: ItemDto = ctx.call(Method::POST, &format!("/items/{id}/promote"), Some(&req), &[])?;
            ctx.ok(format!("ok #{} (promoted from #{id})", item.id));
        }
        Cmd::Done { id, note } => {
            let item = ctx.patch_item(id, UpdateItem { status: Some("done".into()), note, ..Default::default() })?;
            ctx.ok(format!("ok #{} {}", item.id, item.status));
        }
        Cmd::Discard { id, note } => {
            let item = ctx.patch_item(id, UpdateItem { status: Some("discarded".into()), note, ..Default::default() })?;
            ctx.ok(format!("ok #{} {}", item.id, item.status));
        }
        Cmd::Pr { id, urls, clear } => {
            let mut all = Vec::new();
            if !clear {
                let (_, item): (_, ItemDto) = ctx.client.call(Method::GET, &format!("/items/{id}"), NO_BODY, &[])?;
                all = item.pr_urls;
                all.extend(urls);
            }
            let item = ctx.patch_item(id, UpdateItem { pr_urls: Some(all), ..Default::default() })?;
            ctx.ok(format!("ok #{} prs: {}", item.id, if item.pr_urls.is_empty() { "none".into() } else { item.pr_urls.join(" ") }));
        }
        Cmd::Note { id, text } => {
            let (machine, model) = ctx.worker()?;
            let req = CreateEvent {
                body: text,
                actor: Some(ctx.g.agent.clone()),
                machine: Some(machine),
                model: Some(model),
            };
            let _: EventDto = ctx.call(Method::POST, &format!("/items/{id}/events"), Some(&req), &[])?;
            ctx.ok(format!("ok #{id} note"));
        }
        Cmd::Link { from, to, relation } => {
            let req = ItemLinkDto { to_id: to, relation };
            let l: ItemLinkDto = ctx.call(Method::POST, &format!("/items/{from}/links"), Some(&req), &[])?;
            ctx.ok(format!("ok #{from} {} #{}", l.relation, l.to_id));
        }
        Cmd::Unlink { from, to, relation } => {
            ctx.client.delete(&format!("/items/{from}/links/{to}/{relation}"))?;
            println!("ok unlinked #{from} {relation} #{to}");
        }
        Cmd::Rm { id } => {
            ctx.client.delete(&format!("/items/{id}"))?;
            println!("ok deleted #{id}");
        }
        Cmd::Release { tag } => {
            let slug = ctx.slug()?;
            let (machine, model) = ctx.worker()?;
            let req = ReleaseRequest {
                tag,
                agent: Some(ctx.g.agent.clone()),
                machine: Some(machine),
                model: Some(model),
            };
            let r: ReleaseResponse = ctx.call(Method::POST, &format!("/projects/{slug}/release"), Some(&req), &[])?;
            let ids: Vec<String> = r.shipped.iter().map(|i| format!("#{i}")).collect();
            ctx.ok(format!("ok {} {}: {} shipped {}", r.project.slug, req.tag, ids.len(), ids.join(" ")).trim_end());
        }
        Cmd::Ship { id, tag } => {
            let tag = if tag == "main" { String::new() } else { tag };
            let item = ctx.patch_item(id, UpdateItem { released_in: Some(tag), ..Default::default() })?;
            ctx.ok(format!("ok #{} {}", item.id, item.released_in.as_deref().unwrap_or("main")));
        }
        Cmd::Version { ver, next } => {
            let slug = ctx.slug()?;
            let p = ctx.patch_project(&slug, &UpdateProject { version: Some(ver), next_version: next, ..Default::default() })?;
            ctx.ok(format!("ok {} {}", p.slug, p.version));
        }
        Cmd::Focus { text, clear } => {
            let slug = ctx.slug()?;
            let focus = if clear { Some(String::new()) } else { text };
            match focus {
                Some(f) => {
                    let p = ctx.patch_project(&slug, &UpdateProject { focus: Some(f), ..Default::default() })?;
                    ctx.ok(format!("ok {} focus", p.slug));
                }
                None => {
                    let p: ProjectDto = ctx.call(Method::GET, &format!("/projects/{slug}"), NO_BODY, &[])?;
                    ctx.ok(format!("focus: {}", p.focus));
                }
            }
        }
        Cmd::Rename { name } => {
            let slug = ctx.slug()?;
            let p = ctx.patch_project(&slug, &UpdateProject { name: Some(name), ..Default::default() })?;
            ctx.ok(format!("ok {} name: {}", p.slug, p.name));
        }
        Cmd::Draft { text, save } => {
            let slug = ctx.slug()?;
            let raw_text = match text {
                Some(t) => t,
                None => read_stdin()?,
            };
            let resp: DraftResponse =
                ctx.call(Method::POST, &format!("/projects/{slug}/draft"), Some(&DraftRequest { raw_text }), &[])?;
            if !ctx.g.json {
                if let Some(w) = &resp.warning {
                    eprintln!("warn: {}", w.lines().next().unwrap_or(""));
                }
                for (n, p) in resp.proposals.iter().enumerate() {
                    println!("{}", proposal_line(n + 1, p));
                }
            }
            if save {
                let (machine, model) = ctx.worker()?;
                for p in resp.proposals {
                    let req = CreateItem {
                        item_type: p.item_type,
                        status: Some(p.status),
                        priority: Some(p.priority),
                        parent_id: p.parent_id,
                        title: p.title,
                        body: Some(p.body),
                        agent: Some(ctx.g.agent.clone()),
                        machine: Some(machine.clone()),
                        model: Some(model.clone()),
                        links: vec![],
                    };
                    let item: ItemDto = ctx.call(Method::POST, &format!("/projects/{slug}/items"), Some(&req), &[])?;
                    ctx.ok(format!("ok #{}", item.id));
                }
            }
        }
        Cmd::Projects => {
            let projects: Vec<ProjectDto> = ctx.call(Method::GET, "/projects", NO_BODY, &[])?;
            if !ctx.g.json {
                for p in &projects {
                    println!("{}", project_line(p));
                }
            }
        }
        Cmd::Init { slug, name, repo, host, version } => {
            let req = CreateProject {
                slug,
                name,
                repo: repo.or_else(project::origin_url),
                host: host.or_else(project::hostname),
                version,
                ..Default::default()
            };
            let p: ProjectDto = ctx.call(Method::POST, "/projects", Some(&req), &[])?;
            ctx.ok(format!("ok project {}", p.slug));
        }
    }
    Ok(())
}

fn main() {
    if let Err(e) = run(Cli::parse()) {
        eprintln!("trk: {e}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Cli {
        Cli::try_parse_from(std::iter::once("trk").chain(args.iter().copied())).unwrap()
    }

    #[test]
    fn parses_globals_anywhere() {
        let c = parse(&[
            "ls", "--url", "http://h/", "-p", "demo", "--json", "--all", "--agent", "claude", "--machine", "devbox",
            "--model", "claude-opus-4",
        ]);
        assert_eq!(c.g.url.as_deref(), Some("http://h/"));
        assert_eq!(c.g.project.as_deref(), Some("demo"));
        assert_eq!(c.g.agent, "claude");
        assert_eq!(c.g.machine.as_deref(), Some("devbox"));
        assert_eq!(c.g.model.as_deref(), Some("claude-opus-4"));
        assert!(c.g.json);
        assert_eq!(c.cmd, Cmd::Ls { status: None, item_type: None, all: true, query: None });
    }

    #[test]
    fn worker_requires_model_and_machine() {
        let mk = |agent: &str, machine: Option<&str>, model: Option<&str>| Ctx {
            g: Global {
                url: None,
                token: None,
                project: None,
                agent: agent.into(),
                machine: machine.map(Into::into),
                model: model.map(Into::into),
                json: false,
            },
            client: Client::new("http://localhost", None),
        };
        assert_eq!(
            mk("agent", Some(" devbox "), Some(" gemini-4 ")).worker().unwrap(),
            ("devbox".into(), "gemini-4".into())
        );
        assert_eq!(mk("human", Some("laptop"), None).worker().unwrap(), ("laptop".into(), String::new()));
        assert!(mk("agent", Some("devbox"), None).worker().is_err());
        assert!(mk("agent", Some("devbox"), Some("  ")).worker().is_err());
    }

    #[test]
    fn parses_ls_filters() {
        let c = parse(&["ls", "--status", "done", "--type", "bug", "-q", "login"]);
        assert_eq!(
            c.cmd,
            Cmd::Ls { status: Some("done".into()), item_type: Some("bug".into()), all: false, query: Some("login".into()) }
        );
    }

    #[test]
    fn parses_add() {
        let c = parse(&["add", "bug", "login broken", "--pri", "p1", "--parent", "3", "--blocks", "7", "--body", "b"]);
        assert_eq!(
            c.cmd,
            Cmd::Add {
                item_type: "bug".into(),
                title: "login broken".into(),
                status: None,
                pri: Some("p1".into()),
                parent: Some(3),
                blocks: Some(7),
                body: Some("b".into()),
            }
        );
    }

    #[test]
    fn parses_set_and_done() {
        let c = parse(&["set", "4", "wip", "starting", "--clear-parent"]);
        assert_eq!(
            c.cmd,
            Cmd::Set {
                id: 4,
                status: "wip".into(),
                note: Some("starting".into()),
                pri: None,
                title: None,
                parent: None,
                clear_parent: true,
            }
        );
        assert!(Cli::try_parse_from(["trk", "set", "4", "wip", "--parent", "2", "--clear-parent"]).is_err());
        assert_eq!(parse(&["done", "4"]).cmd, Cmd::Done { id: 4, note: None });
        assert_eq!(
            parse(&["promote", "9", "Ship it", "--pri", "p1", "--body", "spec"]).cmd,
            Cmd::Promote { id: 9, title: Some("Ship it".into()), pri: Some("p1".into()), body: Some("spec".into()) }
        );
        assert_eq!(parse(&["promote", "9"]).cmd, Cmd::Promote { id: 9, title: None, pri: None, body: None });
        assert_eq!(parse(&["discard", "4", "dup"]).cmd, Cmd::Discard { id: 4, note: Some("dup".into()) });
    }

    #[test]
    fn parses_pr() {
        assert_eq!(
            parse(&["pr", "4", "https://github.com/o/r/pull/1", "https://github.com/o/r/pull/2"]).cmd,
            Cmd::Pr { id: 4, urls: vec!["https://github.com/o/r/pull/1".into(), "https://github.com/o/r/pull/2".into()], clear: false }
        );
        assert_eq!(parse(&["pr", "4", "--clear"]).cmd, Cmd::Pr { id: 4, urls: vec![], clear: true });
        assert!(Cli::try_parse_from(["trk", "pr", "4"]).is_err());
        assert!(Cli::try_parse_from(["trk", "pr", "4", "u", "--clear"]).is_err());
    }

    #[test]
    fn link_defaults_to_blocks() {
        assert_eq!(parse(&["link", "1", "2"]).cmd, Cmd::Link { from: 1, to: 2, relation: "blocks".into() });
        assert_eq!(
            parse(&["unlink", "1", "2", "relates"]).cmd,
            Cmd::Unlink { from: 1, to: 2, relation: "relates".into() }
        );
    }

    #[test]
    fn parses_project_commands() {
        assert_eq!(
            parse(&["version", "v1.0.0", "--next", "v1.1.0"]).cmd,
            Cmd::Version { ver: "v1.0.0".into(), next: Some("v1.1.0".into()) }
        );
        assert_eq!(parse(&["release", "v0.6.0"]).cmd, Cmd::Release { tag: "v0.6.0".into() });
        assert_eq!(parse(&["ship", "50", "main"]).cmd, Cmd::Ship { id: 50, tag: "main".into() });
        assert!(Cli::try_parse_from(["trk", "ship", "50"]).is_err());
        assert_eq!(parse(&["focus", "--clear"]).cmd, Cmd::Focus { text: None, clear: true });
        assert!(Cli::try_parse_from(["trk", "focus", "x", "--clear"]).is_err());
        assert_eq!(
            parse(&["rename", "Issue Tracker", "-p", "demo"]).cmd,
            Cmd::Rename { name: "Issue Tracker".into() }
        );
        assert!(Cli::try_parse_from(["trk", "rename"]).is_err());
        assert_eq!(parse(&["draft", "--save"]).cmd, Cmd::Draft { text: None, save: true });
        assert_eq!(
            parse(&["init", "demo", "--version", "v0.3.0"]).cmd,
            Cmd::Init { slug: "demo".into(), name: None, repo: None, host: None, version: Some("v0.3.0".into()) }
        );
    }

    #[test]
    fn rejects_bad_input() {
        assert!(Cli::try_parse_from(["trk", "show", "abc"]).is_err());
        assert!(Cli::try_parse_from(["trk", "nope"]).is_err());
        assert!(Cli::try_parse_from(["trk"]).is_err());
    }
}
