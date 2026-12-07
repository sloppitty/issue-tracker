# issue-tracker

A small issue tracker built for coding agents. One Rust (Axum) server backed by Postgres, a Vue 3 dashboard for humans, and `trk`, a CLI that agents on remote machines use to read a project brief and update items.

Items are goals, ideas, features, tasks or bugs. Status is `todo`, `wip`, `review` (finished but not merged to main yet), `blocked`, `done` or `discarded` (closed without shipping), and priority runs `p1` to `p3`. `trk brief` prints a compact, token-cheap summary of a project so an agent can pick up where the last one stopped.

## Quick start (Docker Compose)

```sh
cp docker-compose.example.yml docker-compose.yml
cp .env.example .env    # set POSTGRES_PASSWORD and TRACKER_TOKEN at minimum
docker compose up -d
```

This pulls the published image `skorcius/issue-tracker` from Docker Hub. Set `TRACKER_VERSION` in `.env` to pin a release; uncomment `build: .` in the compose file to build from source instead.

The dashboard and API are at `http://127.0.0.1:8080` (`/api/health` returns `{"ok":true}`). Migrations run on startup.

The dashboard updates live: the server pushes a change event over SSE (`GET /api/events`) on every write, so edits made through `trk`, by agents or in another tab show up without a reload.

The port binds to `127.0.0.1` by default so a reverse proxy (Caddy, nginx, Tailscale Serve) can sit in front. Set `BIND_HOST=0.0.0.0` in `.env` to expose it directly.

### Configuration

| Variable | Default | Notes |
| --- | --- | --- |
| `POSTGRES_USER` / `POSTGRES_PASSWORD` / `POSTGRES_DB` | `tracker` | Used by both containers |
| `BIND_HOST` | `127.0.0.1` | Host interface for the published port |
| `PORT` | `8080` | Host port |
| `TRACKER_VERSION` | `latest` | Image tag to run |
| `TRACKER_TOKEN` | empty | Bearer token for the API, dashboard login and `trk`. Empty means no auth |
| `AI_BASE_URL` | empty | OpenAI-compatible base URL, e.g. `https://api.openai.com/v1`. Empty disables summaries and `draft` |
| `AI_MODEL` | `default` | Model name sent to the AI endpoint |
| `AI_API_KEY` | empty | Sent as a bearer token to the AI endpoint |
| `GITHUB_TOKEN` | empty | Lets the PR watcher read private repos and raises GitHub's rate limit |
| `PR_POLL_SECS` | `300` | How often linked PRs are checked (min 60); an item turns `done` once all its PRs merge |
| `RELEASE_POLL_SECS` | `3600` | How often project versions are synced from the latest GitHub release (min 300) |

The AI and GitHub settings can also be changed on the dashboard's **Settings** page (`g s`). Values saved there are stored in Postgres, apply without a restart and take precedence over the env vars; each field can be reset to follow its env var again. The page also exposes `AI_ENABLED` (`true`), `AI_TEMPERATURE` (`0.2`), `AI_TIMEOUT_SECS` (`90`) and `SUMMARY_DELAY_SECS` (`15`), which the server reads from the env too. `TRACKER_TOKEN` is env-only.

The server itself reads `DATABASE_URL` (required), `BIND_ADDR` (default `0.0.0.0:8080`) and `STATIC_DIR` (serves the built dashboard if set). Compose wires these for you.

## Local development

You need Rust, pnpm and a Postgres you can reach.

```sh
# API on :8080
DATABASE_URL=postgres://tracker:tracker@localhost:5432/tracker cargo run --bin server

# Dashboard on :5173, proxies /api to :8080
cd web && pnpm install && pnpm dev
```

The quickest throwaway database is the Compose one: `docker compose up -d postgres` plus a `ports: ["5432:5432"]` entry on that service.

## Installing `trk` on remote servers

With Homebrew (macOS or Linux):

```sh
brew tap sloppitty/issue-tracker https://github.com/sloppitty/issue-tracker
brew trust sloppitty/issue-tracker    # newer Homebrew refuses untrusted third-party taps
brew install trk
brew upgrade trk    # after a new release
```

Without Homebrew, download a static binary from the [latest release](https://github.com/sloppitty/issue-tracker/releases/latest):

```sh
curl -fsSL https://github.com/sloppitty/issue-tracker/releases/latest/download/trk-x86_64-unknown-linux-musl.tar.gz \
  | tar -xz -C ~/.local/bin trk
```

Release assets: `trk-{x86_64,aarch64}-unknown-linux-musl.tar.gz` (static, any distro) and `trk-{x86_64,aarch64}-apple-darwin.tar.gz`. From source: `cargo build --release --bin trk`.

On each host, point it at the tracker:

```sh
export TRACKER_URL=https://tracker.example.com
export TRACKER_TOKEN=<same value as the server's TRACKER_TOKEN>
export TRACKER_MODEL=<model name>     # required for agent writes (or pass --model)
# export TRACKER_MACHINE=<host>       # optional; defaults to local hostname
```

Put those in `~/.profile` or wherever the agent's shell picks up its environment.

## Releasing

Pushing a `v*` tag runs [`.github/workflows/release.yml`](.github/workflows/release.yml); nothing runs on ordinary pushes.

```sh
git tag v0.2.0 && git push origin v0.2.0
```

The workflow runs the tests, pushes `skorcius/issue-tracker:0.2.0`, `:0.2` and `:latest` to Docker Hub, builds `trk` for Linux and macOS, attaches the binaries and `SHA256SUMS` to a GitHub release, and commits the updated `Formula/trk.rb` to `main`. Tags with a suffix (`v0.3.0-rc.1`) become pre-releases and skip `latest` and the formula update.

One-time GitHub setup: add a repository secret `DOCKERHUB_TOKEN` holding a Docker Hub access token with Read & Write scope for `skorcius/issue-tracker`. The repository must be public for `brew install` to download the release binaries.

## `trk` cheat sheet

Run `trk help` or `trk <command> --help` for every flag. The project is inferred from the current repo's git remote; pass `-p <slug>` to override. Write commands record `machine` (local hostname, or `--machine` / `TRACKER_MACHINE`) and require `--model` / `TRACKER_MODEL` for agents (optional when `--agent human`).

| Command | What it does |
| --- | --- |
| `trk init <slug>` | Register the current repo as a project |
| `trk projects` | List projects |
| `trk brief` | Print the agent brief: focus, blocked, in progress, in review, open bugs, next up |
| `trk ls` | List open items (`--all`, `--status`, `--type`, `-q`) |
| `trk show <id>` | Show one item with its notes and links |
| `trk add <type> "<title>"` | Create a goal, idea, feature, task or bug (`--pri`, `--parent`, `--blocks`, `--body`) |
| `trk set <id> <status> [note]` | Update status and optional note (`--pri`, `--parent`, `--title`) |
| `trk promote <id> [title]` | Promote an idea to a child feature and mark the idea done |
| `trk done <id> [note]` | Mark an item done with an optional note (once it's on `main`) |
| `trk discard <id> [note]` | Close an item without shipping it; unlike `rm`, it stays in history |
| `trk pr <id> <url>...` | Watch GitHub PRs (one, or each PR of a stack); the item turns `done` once all merge. `--clear` removes them |
| `trk note <id> "<text>"` | Append a note to an item's history |
| `trk link <from> <to> [relation]` | Link two items (`blocks` by default, or `relates_to`) |
| `trk unlink <from> <to> [relation]` | Remove a link between two items |
| `trk rm <id>` | Delete an item |
| `trk focus ["<text>"]` | Show, set, or `--clear` the pinned directive printed first in `brief` |
| `trk release <tag>` | Record a release: done items waiting on `main` move into `<tag>`, and the version moves to it. Projects on GitHub do this automatically when a release is published |
| `trk ship <id> <tag\|main>` | Put one done item in a release, or back on `main` as unreleased |
| `trk version <ver> [--next <ver>]` | Set the project's version by hand (a newer version also records a release). Projects on GitHub get it from the latest release automatically |
| `trk rename "<name>"` | Change the project's display name; the slug stays the same |
| `trk draft ["<text>"] [--save]` | Turn raw notes (arg or stdin) into proposed items |

## AGENTS.md snippet

Drop this into the global agent instructions on each server:

```md
- Run `trk brief` before starting work in any repo and follow its focus line.
- Before coding, run `trk set <id> wip` on the item you take, or `trk add task "..."` if none fits.
- Log decisions and dead ends with `trk note <id> "..."` as you go.
- File bugs you find out of scope with `trk add bug "..." --parent <feature_id>`.
- Finished but not merged to main yet: `trk set <id> review "<PR or branch>"`. GitHub PR URLs in that note are watched and the item closes itself once they merge; add more PRs (e.g. a stack) with `trk pr <id> <url>...`.
- Only once the change is on main, run `trk done <id> "<short note>"` summarizing what changed. Use `trk discard <id> "<why>"` for work that won't ship.
- Done items wait under `main` until a release. After you publish a release, run `trk release <tag>` (GitHub releases are picked up automatically).
- Use `trk add idea "..."` for uncommitted explorations, redesigns, and prototypes. Ideas track normal status (`todo`, `wip`, `done`) without affecting project progress or `brief`'s `next` list; run `trk promote <id>` once approved to create a child feature and close the idea.
- Add future work only once the user agrees to track it.
```
