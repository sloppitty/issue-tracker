export type ItemType = "goal" | "idea" | "feature" | "task" | "bug";
/** `review` = finished but not merged to main yet. */
export type Status = "todo" | "wip" | "review" | "blocked" | "done";
export type Priority = "p1" | "p2" | "p3";
export type Relation = "blocks" | "relates_to";

export const ITEM_TYPES: ItemType[] = ["task", "feature", "bug", "idea", "goal"];
export const STATUSES: Status[] = ["todo", "wip", "review", "blocked", "done"];
export const PRIORITIES: Priority[] = ["p1", "p2", "p3"];

export interface AuthStatusResponse {
  auth_required: boolean;
  authenticated: boolean;
}

export interface ProjectStats {
  total: number;
  done: number;
  wip: number;
  blocked: number;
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
}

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
}
