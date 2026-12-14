export type ItemType = "goal" | "idea" | "feature" | "task" | "bug";
/** `review` = finished but not merged to main yet. `discarded` = closed without shipping. */
export type Status = "todo" | "wip" | "review" | "blocked" | "done" | "discarded";
export type Priority = "p1" | "p2" | "p3";
export type Relation = "blocks" | "relates_to";

export const ITEM_TYPES: ItemType[] = ["task", "feature", "bug", "idea", "goal"];
export const STATUSES: Status[] = ["todo", "wip", "review", "blocked", "done", "discarded"];
export const isClosed = (s: Status) => s === "done" || s === "discarded";
export const PRIORITIES: Priority[] = ["p1", "p2", "p3"];

export interface AuthStatusResponse {
  auth_required: boolean;
  authenticated: boolean;
  /** Server has an AI endpoint; decides whether the right rail starts open. */
  ai_enabled?: boolean;
}

export interface ProjectStats {
  total: number;
  done: number;
  wip: number;
  blocked: number;
  /** Subset of `wip` waiting on a merge. */
  review: number;
  /** Items closed as done in the last RECENT_HOURS. */
  done_recent: number;
  /** Subset of `done` merged to main but not in a release yet. */
  unreleased: number;
  open_bugs: number;
  pct: number;
  approx_brief_tokens: number;
}

export interface ProjectDto {
  slug: string;
  name: string;
  repo: string;
  host: string;
  version: string;
  next_version: string;
  focus: string;
  summary: string;
  created_at: string;
  updated_at: string;
  stats: ProjectStats;
  /** Last time any item changed or got a note. */
  last_activity: string;
  /** Title of the item behind last_activity. */
  last_item: string;
}

/** A project with nothing in flight stays "recent" this long, then counts as settled. */
export const RECENT_HOURS = 72;

export interface ItemLinkDto {
  to_id: number;
  relation: Relation;
}

export interface EventDto {
  id: number;
  item_id: number;
  actor: string;
  machine: string;
  model: string;
  body: string;
  created_at: string;
}

export interface ItemDto {
  id: number;
  project_slug: string;
  item_type: ItemType;
  status: Status;
  priority: Priority;
  parent_id: number | null;
  title: string;
  body: string;
  agent: string;
  machine: string;
  model: string;
  created_at: string;
  updated_at: string;
  links: ItemLinkDto[];
  events: EventDto[];
  /** GitHub PRs that deliver this item; the server marks it done once all merge. */
  pr_urls: string[];
  /** When it last became done; null for items closed before release tracking. */
  done_at: string | null;
  /** Release tag that shipped it; null with done_at set means on main, unreleased. */
  released_in: string | null;
}

/** Which part of Done an item belongs to: a release tag, "main" (unreleased), or "" (before tracking). */
export const releaseOf = (i: ItemDto) => i.released_in ?? (i.done_at ? "main" : "");

/** Newest release first: numeric compare of `v1.2.3`-style tags, falling back to text order. */
export function compareTagsDesc(a: string, b: string): number {
  const parts = (t: string) => t.replace(/^v/i, "").split(/[-+]/)[0].split(".").map(Number);
  const pa = parts(a), pb = parts(b);
  if (pa.some(isNaN) || pb.some(isNaN)) return b.localeCompare(a);
  for (let k = 0; k < Math.max(pa.length, pb.length); k++) {
    const d = (pb[k] ?? 0) - (pa[k] ?? 0);
    if (d) return d;
  }
  return 0;
}

export function workerLabel(machine: string, model: string, fallback: string): string {
  const who = model || fallback;
  if (who && machine) return `${who} @ ${machine}`;
  return who || machine;
}

export interface BriefResponse {
  project_slug: string;
  text: string;
  approx_tokens: number;
  typical_json_tokens: number;
}

export interface DraftProposal {
  item_type: ItemType;
  status: Status;
  priority: Priority;
  parent_id: number | null;
  title: string;
  body: string;
}

export interface DraftResponse {
  proposals: DraftProposal[];
  ai_used: boolean;
  warning: string | null;
}

export interface SummaryRefreshResponse {
  project: ProjectDto;
  ai_used: boolean;
  warning: string | null;
}

export interface NewProject {
  slug: string;
  name?: string;
  repo?: string;
  host?: string;
  version?: string;
  next_version?: string;
  focus?: string;
}

export type ProjectPatch = Partial<
  Pick<ProjectDto, "name" | "repo" | "host" | "version" | "next_version" | "focus" | "summary">
>;

export interface NewItem {
  item_type: ItemType;
  status?: Status;
  priority?: Priority;
  parent_id?: number | null;
  title: string;
  body?: string;
  agent?: string;
  machine?: string;
  model?: string;
  links?: ItemLinkDto[];
}

export interface ItemPatch {
  item_type?: ItemType;
  status?: Status;
  priority?: Priority;
  parent_id?: number;
  clear_parent?: boolean;
  title?: string;
  body?: string;
  agent?: string;
  machine?: string;
  model?: string;
  note?: string;
  pr_urls?: string[];
}

// ---------- settings ----------

export interface SettingDto {
  /** Effective value; always empty for secrets (see is_set). */
  value: string;
  source: "settings" | "env" | "default";
  secret: boolean;
  is_set: boolean;
  /** Env var this setting falls back to. */
  env: string;
  env_set: boolean;
}

export interface SettingsResponse {
  values: Record<string, SettingDto>;
  ai_enabled: boolean;
  auth_required: boolean;
  /** [remaining, limit] from GitHub's last response. */
  github_rate: [number, number] | null;
}

/** Unsaved AI fields; omitted ones use the saved settings. Empty api_key = no key. */
export interface AiProbe {
  base_url?: string;
  model?: string;
  api_key?: string;
}

export interface AiTestResponse {
  ok: boolean;
  latency_ms: number;
  reply: string | null;
  error: string | null;
}
