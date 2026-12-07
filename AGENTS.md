# AGENTS.md

## Using `trk` for task tracking

Use the `trk` CLI to read project state and record progress with minimal tokens. It auto-detects the project from `git remote get-url origin` and reads `TRACKER_URL`, `TRACKER_TOKEN`, `TRACKER_MACHINE` (defaults to local hostname), and `TRACKER_MODEL` (required for agent writes; or pass `--model <name>`) from the environment. Pass `-p <slug>` only if auto-detection fails.

1. Start every session by running `trk brief`. Read the `focus:` line first and treat it as the current priority.
2. Before editing code, mark the item you pick up with `trk set <id> wip`. If no item fits, create one with `trk add task "<title>" --status wip`, `trk add idea "<title>"` for exploratory work (see 8), or `trk add bug "<title>" --parent <feature_id>`.
3. Load full context only when needed via `trk show <id>` or `trk ls`. Avoid dumping JSON unless scripting (`--json`).
4. Record important decisions, blockers, or dead ends with `trk note <id> "<one-line note>"`. If an item cannot proceed, mark it `trk set <id> blocked "<reason>"`.
5. Log out-of-scope bugs instead of fixing them silently: `trk add bug "<title>" --parent <id> --blocks <id>`.
6. When the work is finished but not yet on `main` (open PR, unmerged branch), mark it `trk set <id> review "<PR url or branch>"`. Never `trk done` an item whose change hasn't landed on `main`. GitHub PR URLs in that note are watched: the server marks the item `done` once every linked PR merges. Link more with `trk pr <id> <url>...` (e.g. each PR of a stack).
7. Once the change is on `main`, close the item with a short summary of what changed: `trk done <id> "<what changed>"`. When `trk brief` lists `review:` items, check whether they've merged and close them.
8. Use `idea` as the item type for uncommitted work: suggestions, explorations, redesigns, prototypes, and "let's see some options" work. An idea moves through normal statuses (`todo` → `wip` → `done`) as you explore it, without counting toward project progress or `trk brief`'s `next:` list. Once the user approves it, run `trk promote <id>` to create a follow-up `feature` under the idea and mark the idea `done`.
   - `todo`: queued, nobody has started.
   - `wip`: actively working on it now.

   Add future work only after the user agrees to track it.
9. Done items wait under `main` until a release ships them. On GitHub-hosted projects the server copies the version from the latest GitHub release, and each new release moves everything on `main` into it. That sync can lag (rate limits, no `GITHUB_TOKEN`), so check it:
   - If `trk brief`'s `proj:` version is older than `gh release view --json tagName -q .tagName`, run `trk release <that tag>`. Don't use `trk version` for this: `trk release` records which items shipped.
   - After you publish a release yourself, or on non-GitHub hosts, run `trk release <tag>`.
   - Don't guess the next version number. Items on `main` ship in "the next release", whatever it is called (patch, minor or major). The tag is chosen when the release is cut.
   - Fix a single item with `trk ship <id> <tag|main>`.
   - If `trk release` is an unknown command, the installed `trk` is outdated: tell the user (`brew upgrade trk`) and don't work around it.

Statuses: `todo` → `wip` → `review` (finished, not on main yet) → `done`, plus `blocked` at any point and `discarded` (closed without shipping, kept for history).

Quick command reference:

- `trk brief`: compact project snapshot with focus, summary, blocked, wip, review, open bugs, and next up
- `trk ls [--all] [--status <st>] [--type <ty>] [-q <text>]`: list items, hiding `done` and `discarded` by default
- `trk show <id>`: item body, links, and event log
- `trk add <goal|idea|feature|task|bug> "<title>" [--status <st>] [--pri p1|p2|p3] [--parent <id>] [--blocks <id>] [--body "<text>"]`
- `trk set <id> <todo|wip|review|blocked|done|discarded> [note] [--pri <p>] [--parent <id>]`
- `trk promote <id> [title] [--pri <p>] [--body "<text>"]`: create a child feature under an idea and mark the idea done
- `trk done <id> [note]`: only once the change is on `main`
- `trk discard <id> [note]`: close without shipping (unlike `rm`, keeps the item)
- `trk pr <id> <url>... | --clear`: watch GitHub PRs; the item turns `done` when all merge
- `trk release <tag>`: record a release; every done item on `main` moves into `<tag>`
- `trk ship <id> <tag|main>`: put one done item in a release, or back on `main`
- `trk version <ver>`: set the version by hand; only for projects without GitHub releases
- `trk note <id> "<text>"`
- `trk link <from> <to> [blocks|relates_to]` / `trk unlink <from> <to> [relation]`
- `trk focus ["<text>" | --clear]`
- `trk rename "<name>"`: change the project's display name (slug unchanged)
- `trk projects` / `trk init <slug>`

## Working on this repository

- Rust workspace: `crates/shared` (DTOs, repo URL normalization, brief formatter), `crates/server` (Axum + SQLx Postgres + OpenAI-compatible AI client), `crates/cli` (`trk` binary).
- Database migrations live in `migrations/` and run automatically on server startup. Use runtime `sqlx::query` / `sqlx::query_as` so builds do not require a live database.
- Frontend lives in `web/` (Vue 3 + TypeScript + Vite). Always use `pnpm`, never `npm`.
- Deployment templates are `Dockerfile`, `docker-compose.example.yml`, and `.env.example`. Keep machine-specific `docker-compose.yml` and `.env` untracked.
- Verify changes before finishing:
  - `cargo test --workspace`
  - `cargo clippy --workspace --all-targets -- -D warnings`
  - `cd web && pnpm exec vue-tsc --noEmit && pnpm build`
