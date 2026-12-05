# AGENTS.md

## Using `trk` for task tracking

Use the `trk` CLI to read project state and record progress with minimal tokens. It auto-detects the project from `git remote get-url origin` and reads `TRACKER_URL` and `TRACKER_TOKEN` from the environment. Pass `-p <slug>` only if auto-detection fails.

1. Start every session by running `trk brief`. Read the `focus:` line first and treat it as the current priority.
2. Before editing code, mark the item you pick up with `trk set <id> wip`. If no item fits, create one with `trk add task "<title>" --status wip` or `trk add bug "<title>" --parent <feature_id>`. Use `wip` only for a change the user has committed to; exploratory work starts as `idea` (see 8).
3. Load full context only when needed via `trk show <id>` or `trk ls`. Avoid dumping JSON unless scripting (`--json`).
4. Record important decisions, blockers, or dead ends with `trk note <id> "<one-line note>"`. If an item cannot proceed, mark it `trk set <id> blocked "<reason>"`.
5. Log out-of-scope bugs instead of fixing them silently: `trk add bug "<title>" --parent <id> --blocks <id>`.
6. When the work is finished but not yet on `main` (open PR, unmerged branch), mark it `trk set <id> review "<PR url or branch>"`. Never `trk done` an item whose change hasn't landed on `main`.
7. Once the change is on `main`, close the item with a short summary of what changed: `trk done <id> "<what changed>"`. When `trk brief` lists `review:` items, check whether they've merged and close them.
8. Pick a new item's status by how committed the outcome is, not by whether you are busy on it:
   - `idea`: nobody has decided to ship it yet. This covers suggestions, explorations, redesigns, prototypes and "let's see some options" work, even while you are actively producing those options. Keep it `idea`, record progress with `trk note`, and promote it with `trk set <id> todo` (or `wip`) only once the user picks a direction.
   - `todo`: the user wants it, nobody has started.
   - `wip`: the user wants it and you are building the real change now.

   Add future work only after the user agrees to track it.
9. Update releases with `trk version <ver>` only after a release actually ships. `--next` defaults to +1 minor, so pass it only for a different target.

Statuses: `idea` (not committed to, including explorations and prototypes in progress) → `todo` → `wip` → `review` (finished, not on main yet) → `done`, plus `blocked` at any point.

Quick command reference:

- `trk brief`: compact project snapshot with focus, summary, blocked, wip, review, open bugs, and next up
- `trk ls [--all] [--status <st>] [--type <ty>] [-q <text>]`: list items, hiding `done` by default
- `trk show <id>`: item body, links, and event log
- `trk add <goal|feature|task|bug> "<title>" [--status <st>] [--pri p1|p2|p3] [--parent <id>] [--blocks <id>] [--body "<text>"]`
- `trk set <id> <idea|todo|wip|review|blocked|done> [note] [--pri <p>] [--parent <id>]`
- `trk done <id> [note]`: only once the change is on `main`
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
