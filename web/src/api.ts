import { reactive } from "vue";
import type {
  AiProbe,
  AiTestResponse,
  AuthStatusResponse,
  BriefResponse,
  DraftResponse,
  EventDto,
  ItemDto,
  ItemLinkDto,
  ItemPatch,
  NewItem,
  NewProject,
  ProjectDto,
  ProjectPatch,
  Relation,
  SettingsResponse,
  SummaryRefreshResponse,
} from "./types";

/** Shared auth state. Any 401 flips `authenticated` off so App shows the gate. */
export const auth = reactive({ required: false, authenticated: true, aiEnabled: false });

/** Single global toast. */
export const toastState = reactive({ msg: "", error: false, n: 0 });
let toastTimer: ReturnType<typeof setTimeout> | undefined;

export function toast(msg: string, error = false) {
  Object.assign(toastState, { msg, error, n: toastState.n + 1 });
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => (toastState.msg = ""), error ? 4500 : 2400);
}

export function toastError(e: unknown) {
  toast(e instanceof Error ? e.message : String(e), true);
}

export class ApiError extends Error {
  constructor(public status: number, message: string) {
    super(message);
  }
}

async function req<T>(method: string, path: string, body?: unknown): Promise<T> {
  let res: Response;
  try {
    res = await fetch(`/api${path}`, {
      method,
      credentials: "include",
      headers: body === undefined ? undefined : { "Content-Type": "application/json" },
      body: body === undefined ? undefined : JSON.stringify(body),
    });
  } catch {
    throw new ApiError(0, "Backend offline: cannot reach /api");
  }
  if (!res.ok) {
    if (res.status === 401 && path !== "/auth/login") auth.authenticated = false;
    let msg = (await res.text().catch(() => "")).trim();
    try {
      const j = JSON.parse(msg);
      msg = j.error ?? j.message ?? msg;
    } catch {
      /* plain-text body */
    }
    if (res.status >= 502 && res.status <= 504 && !msg) msg = "Backend offline";
    throw new ApiError(res.status, `${res.status}: ${msg || res.statusText}`);
  }
  if (res.status === 204) return undefined as T;
  const text = await res.text();
  return (text ? JSON.parse(text) : undefined) as T;
}

const enc = encodeURIComponent;
const WEB_WORKER = { agent: "human", machine: "web" };

export const api = {
  authStatus: () => req<AuthStatusResponse>("GET", "/auth/status"),
  login: (token: string) => req<AuthStatusResponse>("POST", "/auth/login", { token }),
  logout: () => req<void>("POST", "/auth/logout"),

  projects: () => req<ProjectDto[]>("GET", "/projects"),
  createProject: (p: NewProject) => req<ProjectDto>("POST", "/projects", p),
  patchProject: (slug: string, p: ProjectPatch) => req<ProjectDto>("PATCH", `/projects/${enc(slug)}`, p),
  deleteProject: (slug: string) => req<void>("DELETE", `/projects/${enc(slug)}`),
  brief: (slug: string) => req<BriefResponse>("GET", `/projects/${enc(slug)}/brief?format=json`),
  refreshSummary: (slug: string) => req<SummaryRefreshResponse>("POST", `/projects/${enc(slug)}/summary/refresh`),
  draft: (slug: string, raw_text: string) => req<DraftResponse>("POST", `/projects/${enc(slug)}/draft`, { raw_text }),

  items: (slug: string) => req<ItemDto[]>("GET", `/projects/${enc(slug)}/items`),
  createItem: (slug: string, i: NewItem) => req<ItemDto>("POST", `/projects/${enc(slug)}/items`, { ...WEB_WORKER, ...i }),
  patchItem: (id: number, p: ItemPatch) => req<ItemDto>("PATCH", `/items/${id}`, { ...WEB_WORKER, ...p }),
  promoteItem: (id: number) => req<ItemDto>("POST", `/items/${id}/promote`, WEB_WORKER),
  deleteItem: (id: number) => req<void>("DELETE", `/items/${id}`),
  addEvent: (id: number, body: string, actor = "human") =>
    req<EventDto>("POST", `/items/${id}/events`, { body, actor, machine: WEB_WORKER.machine }),
  addLink: (id: number, to_id: number, relation: Relation) =>
    req<ItemLinkDto>("POST", `/items/${id}/links`, { to_id, relation }),
  removeLink: (id: number, to_id: number, relation: Relation) =>
    req<void>("DELETE", `/items/${id}/links/${to_id}/${relation}`),

  settings: () => req<SettingsResponse>("GET", "/settings"),
  /** `null` drops the saved value so the env var (or default) applies again. */
  saveSettings: (patch: Record<string, string | null>) => req<SettingsResponse>("PUT", "/settings", patch),
  testAi: (p: AiProbe) => req<AiTestResponse>("POST", "/settings/ai/test", p),
  aiModels: (p: AiProbe) => req<string[]>("POST", "/settings/ai/models", p),
};

/** "3m ago" style relative time; falls back to the raw string if unparsable. */
export function ago(iso: string): string {
  const t = Date.parse(iso);
  if (Number.isNaN(t)) return iso;
  const s = Math.max(0, (Date.now() - t) / 1000);
  if (s < 45) return "just now";
  if (s < 3600) return `${Math.round(s / 60)}m ago`;
  if (s < 86400) return `${Math.round(s / 3600)}h ago`;
  if (s < 86400 * 30) return `${Math.round(s / 86400)}d ago`;
  return new Date(t).toISOString().slice(0, 10);
}

/** Compact form of `ago` for dense rows: "3m", "2d". */
export const age = (iso: string) => ago(iso).replace(/ ago$/, "");
