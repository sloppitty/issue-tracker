# Agent instructions for `trk` (global example)

Template for the `trk` section of a machine-wide agent file such as `~/.claude/CLAUDE.md`. It is meant for every project tracked by `trk`, unlike this repo's `AGENTS.md`, which only covers working on the tracker itself. When `trk` changes how agents should work, update this file first, then copy the section below into the managed global file.

## Issue tracking (`trk`)

Work is tracked with the `trk` CLI. It finds the project from the git remote. Run `trk help` for flags. Writes need `TRACKER_MODEL` (or `--model <name>`); `TRACKER_MACHINE` defaults to the hostname.

- **Start:** run `trk brief` and follow its `focus:` line. If `trk` is missing or can't reach the server, say so once and work without it.
- **Project not registered** (`no project matches`): check `trk projects` for it under another slug and use `-p <slug>`. Otherwise ask the user once whether to run `trk init <slug>`. If they decline, don't ask again this session.
- **Before coding:** find the item (`trk ls -q "<keyword>"`) and run `trk set <id> wip`. If none exists, create it with a body saying what's wanted and what done looks like: `trk add <task|bug|feature> "<title>" --status wip --body "..."`. Skip this for trivial fixes and questions.
- **Ideas vs committed work:** pick the item *type* by how committed the outcome is.
  - `idea`: nobody has decided to ship it yet. This covers suggestions, explorations, redesigns, prototypes and "show me some options" work. Create it with `trk add idea "<title>"`. It moves through normal statuses (`todo` → `wip` → `done`) while you explore, without counting toward progress or `brief`'s `next:`. Log progress with `trk note`. Once the user picks a direction, run `trk promote <id>`; this creates a child `feature` and closes the idea.
  - `task` / `feature` / `bug`: the user wants it. Use `todo` if nobody has started, `wip` while you build it.
- **Splitting a feature into tasks:** when a feature has distinct parts that are worth tracking separately, create one task per part under it: `trk add task "<title>" --parent <feature_id> --body "<what this part delivers>"`. This applies whether you do all the parts yourself or delegate them. One task per separable piece of work, not per step; a feature that is one piece stays a single item.
  - Working solo: set each task `wip` as you start it and `review` as you finish it, so the feature shows what is left.
  - Delegating: create the tasks before you delegate, put the task id in each agent's brief, and tell the agent to update only that task.
  - As a delegated agent: run `trk set <id> wip` when you start, `trk note <id> "..."` for decisions and dead ends, `trk set <id> blocked "<reason>"` if stuck, and `trk set <id> review "<PR url or branch>"` when your part is finished. Don't create, close or edit any other item; report anything else you find to the orchestrator.
  - Whoever owns the feature moves it to `review` when all its tasks are in, and closes the feature and its tasks once the change is on `main`.
- **While working:** record decisions and dead ends with `trk note <id> "..."`, and use `trk set <id> blocked "<reason>"` when stuck. Log bugs you find outside the current scope with `trk add bug "..." --parent <id>` rather than fixing them silently.
- **Finish:** if the work is finished but not on `main` yet, run `trk set <id> review "<PR url or branch>"`. GitHub PR URLs in that note are watched, and the server marks the item `done` once every linked PR merges. For a stack, link each PR with `trk pr <id> <url>...`. Without a PR (plain branch), run `trk done <id> "<what changed>"` yourself once it's on `main`. If you're stopping partway, leave the item `wip` with a note. When `trk brief` shows `review:` items with no PR linked, check whether they've merged and close them.
- **Releases:** done items wait on `main` and ship in "the next release". Don't guess its version number: it can be a patch, minor or major, and the tag is picked when the release is cut. On GitHub-hosted projects the server copies the version from the latest GitHub release. If `trk brief`'s `proj:` version is older than `gh release view --json tagName -q .tagName`, run `trk release <that tag>` (not `trk version`, which doesn't record what shipped). After publishing a release yourself, or on other hosts, run `trk release <tag>`. If `trk release` is an unknown command, tell the user to upgrade `trk` (`brew upgrade trk`).
- **Dropped work:** use `trk discard <id> "<why>"` for work that won't ship. It keeps the history; reserve `trk rm` for mistakes.
- **Future work:** add it only once the user has agreed to track it. Don't change `trk focus` or `trk version` unless asked.
- **Statuses:** `todo` → `wip` → `review` (finished, not on main) → `done`, plus `blocked` and `discarded` (closed without shipping).
