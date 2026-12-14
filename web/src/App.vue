<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, reactive, ref, watch } from "vue";
import { startLive, stopLive } from "./live";
import { ago, api, auth, toast, toastError, toastState } from "./api";
import {
  PRIORITIES,
  STATUSES,
  isClosed,
  type BriefResponse,
  type ItemDto,
  type ItemType,
  type Priority,
  type ProjectDto,
  type Status,
  releaseOf,
  compareTagsDesc,
} from "./types";
import LoginGate from "./components/LoginGate.vue";
import ProjectRail from "./components/ProjectRail.vue";
import ItemCard from "./components/ItemCard.vue";
import ItemPicker from "./components/ItemPicker.vue";
import TypePicker from "./components/TypePicker.vue";
import TypeIcon from "./components/TypeIcon.vue";
import DraftStudio from "./components/DraftStudio.vue";
import OverviewPanel from "./components/OverviewPanel.vue";
import SettingsPanel from "./components/SettingsPanel.vue";
import ProgressBar from "./components/ProgressBar.vue";
import RepoLink from "./components/RepoLink.vue";

// ---------- boot / auth ----------
const booting = ref(true);
const bootError = ref("");
const showGate = computed(() => auth.required && !auth.authenticated);

async function boot() {
  booting.value = true;
  bootError.value = "";
  try {
    const s = await api.authStatus();
    auth.required = s.auth_required;
    auth.authenticated = s.authenticated;
    auth.aiEnabled = !!s.ai_enabled;
    if (!showGate.value) {
      await loadProjects();
      liveWanted = true;
      syncLive();
    }
  } catch (e) {
    bootError.value = (e as Error).message;
  } finally {
    booting.value = false;
  }
}
onMounted(boot);

function lock() {
  api.logout().catch(toastError);
  auth.authenticated = false;
}

// ---------- projects ----------
const projects = ref<ProjectDto[]>([]);
const loadingProjects = ref(false);
const store = {
  get: (k: string) => {
    try {
      return localStorage.getItem(k);
    } catch {
      return null;
    }
  },
  set: (k: string, v: string) => {
    try {
      localStorage.setItem(k, v);
    } catch {
      /* storage blocked: preference just won't persist */
    }
  },
};
const activeSlug = ref(store.get("trk.activeSlug") ?? "");
const active = computed(() => projects.value.find((p) => p.slug === activeSlug.value));
watch(activeSlug, (s) => store.set("trk.activeSlug", s));

// Right rail (rough notes + brief): open by default only when the server has AI configured;
// once the viewer toggles it, their choice wins.
const railPref = ref(store.get("trk.rail"));
const railOpen = computed(() => (railPref.value ? railPref.value === "open" : auth.aiEnabled));
function toggleRail() {
  railPref.value = railOpen.value ? "closed" : "open";
  store.set("trk.rail", railPref.value);
}

// ---------- view: fleet overview vs. a single project ----------
type View = "overview" | "project" | "settings";
const view = ref<View>(store.get("trk.view") === "project" ? "project" : "overview");
watch(view, (v) => store.set("trk.view", v));
const onSettings = computed(() => view.value === "settings");
const onOverview = computed(() => !onSettings.value && (view.value === "overview" || !active.value));
const overviewStamp = ref(0);
const rail = ref<InstanceType<typeof ProjectRail>>();

function showOverview() {
  view.value = "overview";
  overviewStamp.value++;
}

/** Open a project (from rail, overview card or triage row), optionally deep-linking one item. */
const highlightId = ref<number | null>(null);
let highlightTimer: ReturnType<typeof setTimeout> | undefined;
function openProject(slug: string, itemId?: number) {
  const same = slug === activeSlug.value;
  view.value = "project";
  activeSlug.value = slug;
  clearTimeout(highlightTimer);
  highlightId.value = null;
  if (itemId == null) return;
  filter.value = "all";
  search.value = "";
  highlightId.value = itemId;
  if (same && !loadingItems.value) settleHighlight();
}
function settleHighlight() {
  const id = highlightId.value;
  if (id == null) return;
  const it = byId.value.get(id);
  if (it?.item_type === "goal") filter.value = "goals"; // goals only list under the Goals filter
  const parent = it?.parent_id == null ? undefined : byId.value.get(it.parent_id);
  if (parent && isFolded(parent)) toggleFold(parent); // nested under a folded feature
  // Done is split by release, and older releases start folded: open the one holding the item.
  const has = (p: Part) => p.list.some((i) => i.id === id) || p.fams.some((x) => x.f.id === id || x.kids.some((k) => k.id === id));
  for (const sec of looseSections.value) for (const p of sec.parts) if (p.key && has(p) && !partOpen(sec.parts, p)) togglePart(p);
  clearTimeout(highlightTimer);
  highlightTimer = setTimeout(() => (highlightId.value = null), 2600);
}

// "g o" → overview, "g p" → last project, "g s" → settings. Ignored while typing.
let gPressed = 0;
function onKey(e: KeyboardEvent) {
  const t = e.target as HTMLElement | null;
  if (e.metaKey || e.ctrlKey || e.altKey || t?.closest("input, textarea, select, [contenteditable]")) return;
  if (e.key === "g") return void (gPressed = Date.now());
  if (Date.now() - gPressed > 900) return;
  gPressed = 0;
  if (e.key === "o") showOverview();
  else if (e.key === "s") view.value = "settings";
  else if (e.key === "p" && active.value) view.value = "project";
}
onMounted(() => window.addEventListener("keydown", onKey));
onBeforeUnmount(() => window.removeEventListener("keydown", onKey));

async function loadProjects() {
  loadingProjects.value = true;
  try {
    projects.value = await api.projects();
    if (!active.value) activeSlug.value = projects.value[0]?.slug ?? "";
  } finally {
    loadingProjects.value = false;
  }
}

function replaceProject(p: ProjectDto) {
  const idx = projects.value.findIndex((x) => x.slug === p.slug);
  if (idx >= 0) projects.value[idx] = p;
}

function onProjectCreated(p: ProjectDto) {
  projects.value.push(p);
  openProject(p.slug);
}

// ---------- items + brief for the active project ----------
const items = ref<ItemDto[]>([]);
const loadingItems = ref(false);
const brief = ref<BriefResponse | null>(null);

async function loadItems() {
  const slug = activeSlug.value;
  if (!slug) return void (items.value = []);
  const list = await api.items(slug);
  if (slug === activeSlug.value) items.value = list; // ignore stale responses after a switch
}

async function loadBrief() {
  const slug = activeSlug.value;
  if (!slug) return void (brief.value = null);
  try {
    const b = await api.brief(slug);
    if (slug === activeSlug.value) brief.value = b;
  } catch (e) {
    toastError(e);
  }
}

/** Re-fetch after a mutation: rail stats, plus the active project's items and brief unless `activeToo` is off. */
async function refresh(activeToo = true) {
  try {
    await Promise.all([loadProjects(), ...(activeToo ? [loadItems(), loadBrief()] : [])]);
    overviewStamp.value++;
  } catch (e) {
    toastError(e);
  }
}

// ---------- live updates pushed by the backend ----------
// Changes are coalesced into one refetch at a time.
let liveTimer: ReturnType<typeof setTimeout> | undefined;
let livePending = false;
let liveActive = false;

function onLiveChange(slug: string | null) {
  livePending = true;
  liveActive ||= slug == null || slug === activeSlug.value;
  liveTimer ??= setTimeout(flushLive, 200);
}
async function flushLive() {
  const activeToo = liveActive;
  livePending = liveActive = false;
  await refresh(activeToo);
  liveTimer = livePending ? setTimeout(flushLive, 200) : undefined;
}

// The stream is held only while the tab is visible, so background tabs do not use up the
// browser's per-origin connections. Every (re)connect refetches, which covers the gap.
let liveWanted = false; // booted and unlocked
function syncLive() {
  if (liveWanted && !document.hidden) startLive(onLiveChange);
  else stopLive();
}
onMounted(() => document.addEventListener("visibilitychange", syncLive));
onBeforeUnmount(() => {
  document.removeEventListener("visibilitychange", syncLive);
  stopLive();
});

watch(
  () => active.value?.slug,
  async (slug, old) => {
    if (focusTimer && old) saveFocus(old, focusDraft.value); // flush a pending focus edit
    focusDraft.value = active.value?.focus ?? "";
    focusState.value = "";
    armedProjDelete.value = false;
    renaming.value = false;
    if (!slug || slug === old) return;
    items.value = [];
    brief.value = null;
    loadingItems.value = true;
    try {
      await Promise.all([loadItems(), loadBrief()]);
    } catch (e) {
      toastError(e);
    } finally {
      loadingItems.value = false;
      settleHighlight();
    }
  },
);

// Locked (via Lock button or any 401): drop loaded data. Unlocked: boot again.
watch(
  () => auth.authenticated,
  (ok) => {
    if (ok && auth.required) return void boot();
    if (!ok) {
      liveWanted = false;
      stopLive();
      projects.value = [];
      items.value = [];
      brief.value = null;
    }
  },
);

// ---------- project header actions ----------
/** `:value` that keeps text typed into a focused field, so a live refresh never eats a half-typed edit. */
const vLiveValue = (el: HTMLInputElement, { value, oldValue }: { value: string; oldValue?: string | null }) => {
  if (document.activeElement !== el || el.value === oldValue) el.value = value;
};

/** GitHub repos follow their latest release, but stay editable in case the sync can't reach GitHub. */
const githubRepo = computed(() => !!active.value?.repo.startsWith("github.com/"));
const versionTitle = computed(() =>
  githubRepo.value
    ? "Synced from the latest GitHub release. Edit, then Enter to set it by hand; a newer version ships what's on main."
    : "Current version. Edit, then Enter to save; a newer version ships what's on main.",
);

async function patchVersion(ev: Event) {
  const p = active.value;
  const el = ev.target as HTMLInputElement;
  const v = el.value.trim();
  if (!p || !v || v === p.version) return void (el.value = p?.version ?? "");
  try {
    replaceProject(await api.patchProject(p.slug, { version: v }));
    toast(`${p.slug} version → ${v}`);
    loadBrief();
  } catch (e) {
    el.value = p.version;
    toastError(e);
  }
}

/** Display name: click to edit, Enter or blur saves, Escape cancels. The slug never changes. */
const NAME_MAX = 80; // mirrors the server's cap
const renaming = ref(false);
const nameInput = ref<HTMLInputElement>();

async function startRename() {
  renaming.value = true;
  await nextTick();
  nameInput.value?.select();
}

async function saveName() {
  if (!renaming.value) return; // blur after Enter/Escape already handled it
  const p = active.value;
  const v = nameInput.value?.value.trim() ?? "";
  renaming.value = false;
  if (!p || v === p.name) return;
  if (!v) return toast("Name can't be empty", true);
  try {
    replaceProject(await api.patchProject(p.slug, { name: v }));
    toast(`Renamed ${p.slug} to ${v}`);
  } catch (e) {
    toastError(e);
  }
}

const refreshingSummary = ref(false);
async function refreshSummary() {
  const p = active.value;
  if (!p) return;
  refreshingSummary.value = true;
  try {
    const r = await api.refreshSummary(p.slug);
    replaceProject(r.project);
    toast(r.ai_used ? "Summary refreshed by local AI" : `Heuristic fallback summary${r.warning ? `: ${r.warning}` : ""}`);
    loadBrief();
  } catch (e) {
    toastError(e);
  } finally {
    refreshingSummary.value = false;
  }
}

const armedProjDelete = ref(false);
let disarmTimer: ReturnType<typeof setTimeout> | undefined;
async function deleteProject() {
  const p = active.value;
  if (!p) return;
  if (!armedProjDelete.value) {
    armedProjDelete.value = true;
    clearTimeout(disarmTimer);
    disarmTimer = setTimeout(() => (armedProjDelete.value = false), 4000);
    return;
  }
  armedProjDelete.value = false;
  try {
    await api.deleteProject(p.slug);
    projects.value = projects.value.filter((x) => x.slug !== p.slug);
    activeSlug.value = projects.value[0]?.slug ?? "";
    if (!activeSlug.value) items.value = [];
    showOverview();
    toast(`Deleted project ${p.slug}`);
  } catch (e) {
    toastError(e);
  }
}

// ---------- pinned agent focus ----------
const focusDraft = ref("");
const focusState = ref<"" | "saving" | "saved">("");
let focusTimer: ReturnType<typeof setTimeout> | undefined;

function onFocusInput() {
  clearTimeout(focusTimer);
  const slug = activeSlug.value;
  focusTimer = setTimeout(() => saveFocus(slug, focusDraft.value), 400);
}

async function saveFocus(slug = activeSlug.value, value = focusDraft.value) {
  clearTimeout(focusTimer);
  focusTimer = undefined;
  const p = projects.value.find((x) => x.slug === slug);
  const v = value.trim();
  if (!p || v === p.focus) return;
  if (slug === activeSlug.value) focusState.value = "saving";
  try {
    replaceProject(await api.patchProject(slug, { focus: v }));
    if (slug === activeSlug.value) {
      focusState.value = "saved";
      loadBrief();
    }
  } catch (e) {
    focusState.value = "";
    toastError(e);
  }
}

// Adopt a focus set elsewhere (CLI, another tab) unless an edit here is waiting to be saved.
// Our own save comes back trimmed; leave the draft alone then, the user may still be typing.
watch(
  () => active.value?.focus,
  (f = "") => {
    if (!focusTimer && f !== focusDraft.value.trim()) focusDraft.value = f;
  },
);

function clearFocus() {
  focusDraft.value = "";
  saveFocus();
}

// ---------- tree helpers ----------
const byId = computed(() => new Map(items.value.map((i) => [i.id, i])));
const children = computed(() => {
  const m = new Map<number, ItemDto[]>();
  for (const i of items.value) {
    if (i.parent_id == null) continue;
    const list = m.get(i.parent_id) ?? [];
    list.push(i);
    m.set(i.parent_id, list);
  }
  return m;
});

function progress(id: number) {
  let done = 0;
  let total = 0;
  let wip = 0;
  let blocked = 0;
  const seen = new Set<number>([id]);
  const walk = (pid: number) => {
    for (const c of children.value.get(pid) ?? []) {
      if (seen.has(c.id)) continue;
      seen.add(c.id);
      if (c.item_type !== "goal" && c.item_type !== "idea" && c.status !== "discarded") {
        total++;
        if (c.status === "done") done++;
        else if (c.status === "wip" || c.status === "review") wip++;
        else if (c.status === "blocked") blocked++;
      }
      walk(c.id);
    }
  };
  walk(id);
  return { done, total, wip, blocked, pct: total ? Math.round((done / total) * 100) : 0 };
}

const goals = computed(() => items.value.filter((i) => i.item_type === "goal").map((g) => ({ g, ...progress(g.id) })));
const parentCandidates = computed(() =>
  items.value.filter((i) => i.item_type === "goal" || i.item_type === "feature" || i.item_type === "idea"),
);

// ---------- filters + sections ----------
type Filter = "all" | "bugs" | "wip" | "missing" | "ideas" | "goals" | "done";
/** Third entry: the type a filter is about, shown as its icon on the tab. */
const FILTERS: [Filter, string, ItemType?][] = [
  ["all", "All"],
  ["bugs", "Bugs", "bug"],
  ["wip", "Active"],
  ["missing", "Next"],
  ["ideas", "Ideas", "idea"],
  ["goals", "Goals", "goal"],
  ["done", "Closed"],
];
const filter = ref<Filter>("all");
const search = ref("");
const PRI_RANK: Record<Priority, number> = { p1: 0, p2: 1, p3: 2 };
const PRI_LABEL: Record<Priority, string> = { p1: "High", p2: "Normal", p3: "Low" };

function matches(i: ItemDto, f: Filter) {
  if (f === "bugs") return i.item_type === "bug" && !isClosed(i.status);
  if (f === "wip") return i.status === "wip" || i.status === "review" || i.status === "blocked";
  if (f === "missing") return i.status === "todo" && i.item_type !== "idea";
  if (f === "ideas") return i.item_type === "idea";
  if (f === "goals") return i.item_type === "goal";
  if (f === "done") return isClosed(i.status);
  return true;
}
const filterCounts = computed(() => {
  const c = {} as Record<Filter, number>;
  for (const [f] of FILTERS) c[f] = items.value.filter((i) => matches(i, f)).length;
  return c;
});

const visible = computed(() => {
  const q = search.value.trim().toLowerCase();
  const f = filter.value;
  return items.value
    .filter((i) => (!q || `#${i.id} ${i.title} ${i.body}`.toLowerCase().includes(q)) && matches(i, f))
    .sort((a, b) => PRI_RANK[a.priority] - PRI_RANK[b.priority] || a.id - b.id);
});

/** Most recently changed first. Notes don't bump `updated_at`, so for closed items this is close time. */
const latestFirst = (a: ItemDto, b: ItemDto) => b.updated_at.localeCompare(a.updated_at) || b.id - a.id;

/** Ordered by how soon each needs a human: stuck work first, shipped work last. Every item lands in exactly one. */
const sections = computed(() => {
  const v = visible.value;
  if (filter.value === "goals") return [{ title: "Goals", list: v }];
  const rest = v.filter((i) => i.item_type !== "goal");
  const waiting = (i: ItemDto) => i.status === "todo";
  return [
    { title: "Blocked", list: rest.filter((i) => i.status === "blocked") },
    { title: "In progress", list: rest.filter((i) => i.status === "wip") },
    { title: "In review", list: rest.filter((i) => i.status === "review") },
    { title: "Bugs", list: rest.filter((i) => i.item_type === "bug" && waiting(i)) },
    { title: "Up next", list: rest.filter((i) => i.item_type !== "bug" && i.item_type !== "idea" && waiting(i)) },
    { title: "Ideas", list: rest.filter((i) => i.item_type === "idea" && waiting(i)) },
    { title: "Done", list: rest.filter((i) => i.status === "done").sort(latestFirst) },
    { title: "Discarded", list: rest.filter((i) => i.status === "discarded").sort(latestFirst) },
  ].filter((s) => s.list.length);
});

// ---------- group by feature ----------
// Tasks (and bugs) whose parent is a feature list under that feature instead of in a status
// section. Open features head the list; finished ones sit at the top of Done/Discarded.
// Features with nothing under them stay in the status sections.
const groupByFeature = ref(store.get("trk.groupByFeature") !== "off");
watch(groupByFeature, (on) => store.set("trk.groupByFeature", on ? "on" : "off"));
/** Folded features. A closed feature starts folded unless a filter or search is narrowing the list. */
const collapsed = ref(new Set<number>());
const expandedClosed = ref(new Set<number>());
const STATUS_RANK: Record<Status, number> = { blocked: 0, wip: 1, review: 2, todo: 3, done: 4, discarded: 5 };
const byStatus = (a: ItemDto, b: ItemDto) =>
  STATUS_RANK[a.status] - STATUS_RANK[b.status] ||
  (isClosed(a.status) ? latestFirst(a, b) : PRI_RANK[a.priority] - PRI_RANK[b.priority] || a.id - b.id);

const grouping = computed(() => groupByFeature.value && filter.value !== "goals");
/** Each feature with its matching children. Shown when the feature or any child matches the filter. */
const families = computed(() => {
  if (!grouping.value) return [];
  const shown = new Set(visible.value.map((i) => i.id));
  return items.value
    .filter((f) => f.item_type === "feature" && children.value.get(f.id)?.length)
    .map((f) => {
      const own = children.value.get(f.id)!.filter((k) => !isFamily(k));
      return { f, kids: own.filter((k) => shown.has(k.id)).sort(byStatus), all: own.length };
    })
    .filter(({ f, kids }) => kids.length || shown.has(f.id))
    .sort((a, b) => byStatus(a.f, b.f))
    .map((x) => ({ ...x, ...progress(x.f.id) }));
});
/** A feature with children heads its own family, so it is not also listed under its parent. */
const isFamily = (i: ItemDto) => i.item_type === "feature" && !!children.value.get(i.id)?.length;
const nestedIds = computed(() => new Set(families.value.flatMap(({ f, kids }) => [f.id, ...kids.map((k) => k.id)])));
type Family = (typeof families.value)[number];
/** A closed feature whose shown tasks are all closed too: finished work, listed at the top of Done/Discarded. */
const finished = (x: Family) => isClosed(x.f.status) && x.kids.every((k) => isClosed(k.status));
/** Open features on top, then status sections minus anything listed under a feature. */
const looseSections = computed(() => {
  const fams = families.value;
  const loose = (list: ItemDto[]) => list.filter((i) => !nestedIds.value.has(i.id));
  const listOf = (title: string) => sections.value.find((s) => s.title === title)?.list ?? [];
  const closed = (title: string, status: Status) => ({
    title,
    fams: fams.filter((x) => finished(x) && x.f.status === status),
    list: loose(listOf(title)),
  });
  return [
    { title: "Features", fams: fams.filter((x) => !finished(x)), list: [] as ItemDto[] },
    ...sections.value
      .filter((s) => s.title !== "Done" && s.title !== "Discarded")
      .map((s) => ({ ...s, fams: [] as Family[], list: loose(s.list) })),
    closed("Done", "done"),
    closed("Discarded", "discarded"),
  ]
    .filter((s) => s.fams.length || s.list.length)
    .map((s) => ({ ...s, parts: s.title === "Done" ? releaseParts(s.fams, s.list) : [{ key: "", ...s }] }));
});

// ---------- Done by release ----------
// Done splits into "main" (merged, not released yet), one part per release tag, and "earlier"
// (closed before release tracking existed). A feature family goes where the feature goes.
type Part = { key: string; fams: Family[]; list: ItemDto[] };
function releaseParts(fams: Family[], list: ItemDto[]): Part[] {
  const parts = new Map<string, Part>();
  const part = (key: string) => parts.get(key) ?? parts.set(key, { key, fams: [], list: [] }).get(key)!;
  for (const x of fams) part(releaseOf(x.f) || "earlier").fams.push(x);
  for (const i of list) part(releaseOf(i) || "earlier").list.push(i);
  // Nothing tracked yet: keep Done flat, as it was before release tracking.
  if (parts.size === 1 && parts.has("earlier")) return [{ ...parts.get("earlier")!, key: "" }];
  const rank = (k: string) => (k === "main" ? 0 : k === "earlier" ? 2 : 1);
  return [...parts.values()].sort((a, b) => rank(a.key) - rank(b.key) || compareTagsDesc(a.key, b.key));
}
/** Release parts the user folded or unfolded, keyed by project + part. Main and the newest release start open. */
const partToggled = ref(new Set<string>());
function partOpen(parts: Part[], p: Part) {
  if (search.value.trim()) return true;
  const firstRelease = parts.find((x) => x.key !== "main" && x.key !== "earlier");
  const byDefault = p.key === "main" || p === firstRelease;
  return byDefault !== partToggled.value.has(`${activeSlug.value}:${p.key}`);
}
function togglePart(p: Part) {
  const k = `${activeSlug.value}:${p.key}`;
  if (!partToggled.value.delete(k)) partToggled.value.add(k);
}
function partHint(p: Part) {
  if (p.key === "main") return "merged, ships in the next release";
  return p.key === "earlier" ? "closed before release tracking" : "";
}
const closedStartsFolded = (f: ItemDto) => isClosed(f.status) && filter.value === "all" && !search.value.trim();
function isFolded(f: ItemDto) {
  return closedStartsFolded(f) ? !expandedClosed.value.has(f.id) : collapsed.value.has(f.id);
}
function toggleFold(f: ItemDto) {
  const set = closedStartsFolded(f) ? expandedClosed.value : collapsed.value;
  if (!set.delete(f.id)) set.add(f.id);
}

// ---------- quick add composer ----------
const composerOpen = ref(false);
const savingItem = ref(false);
const blankItem = () => ({
  item_type: "task" as ItemType,
  status: "todo" as Status,
  priority: "p2" as Priority,
  parent_id: null as number | null,
  blocks: false,
  title: "",
  body: "",
});
const draft = reactive(blankItem());

async function createItem() {
  const slug = activeSlug.value;
  const title = draft.title.trim();
  if (!title) return toast("Enter a title first", true);
  savingItem.value = true;
  try {
    const it = await api.createItem(slug, {
      item_type: draft.item_type,
      status: draft.status,
      priority: draft.priority,
      parent_id: draft.parent_id,
      title,
      body: draft.body.trim() || undefined,
      agent: "human",
      links: draft.blocks && draft.parent_id != null ? [{ to_id: draft.parent_id, relation: "blocks" }] : undefined,
    });
    Object.assign(draft, blankItem());
    composerOpen.value = false;
    toast(`Added #${it.id} (${it.item_type})`);
    refresh();
  } catch (e) {
    toastError(e);
  } finally {
    savingItem.value = false;
  }
}

// ---------- brief ----------
/** Split each line into its `key:` and the rest so the template can set the keys apart. */
const briefLines = computed(() =>
  (brief.value?.text ?? "").split("\n").map((line) => {
    const m = /^([a-z_ ]+:)(.*)$/.exec(line);
    return m ? { k: m[1], v: m[2] } : { k: "", v: line };
  }),
);

async function copyBrief() {
  if (!brief.value) return;
  try {
    await navigator.clipboard.writeText(brief.value.text);
    toast("Brief copied to clipboard");
  } catch {
    toast("Clipboard unavailable (needs https or localhost)", true);
  }
}
</script>

<template>
  <div v-if="booting && !projects.length" class="center-screen muted">Connecting to tracker…</div>

  <div v-else-if="bootError" class="center-screen">
    <div class="offline">
      <h1>Can't reach the tracker</h1>
      <p class="mono c-red">{{ bootError }}</p>
      <p class="muted">Start the server on <span class="mono">127.0.0.1:8080</span>, then retry.</p>
      <button class="btn btn-primary" @click="boot">Retry</button>
    </div>
  </div>

  <LoginGate v-else-if="showGate" @unlocked="auth.authenticated = true" />

  <div v-else class="app" :class="{ 'is-overview': onOverview || onSettings, 'no-rail': !railOpen }">
    <ProjectRail
      ref="rail"
      :projects="projects"
      :active-slug="activeSlug"
      :overview="onOverview"
      :show-lock="auth.required && auth.authenticated"
      :settings="onSettings"
      :loading="loadingProjects"
      @select="openProject($event)"
      @overview="showOverview"
      @settings="view = 'settings'"
      @created="onProjectCreated"
      @lock="lock"
    />

    <main v-if="onSettings" class="col mid">
      <SettingsPanel />
    </main>

    <!-- ===== Overview (spans center + right) ===== -->
    <main v-else-if="onOverview" class="col mid">
      <OverviewPanel
        :projects="projects"
        :stamp="overviewStamp"
        @open="(slug, id) => openProject(slug, id)"
        @new-project="rail?.openForm()"
      />
    </main>

    <!-- ===== Project ===== -->
    <main v-else-if="active" class="col mid">
      <div class="page">
        <nav class="crumbs">
          <span>
            <button class="link-btn" @click="showOverview">Overview</button>
            <span class="sep">/</span>
            <span class="cur">{{ active.name || active.slug }}</span>
          </span>
          <span class="acts">
            <button class="link-btn" :aria-pressed="railOpen" @click="toggleRail">
              {{ railOpen ? "Hide panel" : "Notes & brief" }}
            </button>
            <button class="link-btn" :disabled="refreshingSummary" @click="refreshSummary">
              {{ refreshingSummary ? "Summarizing…" : "Refresh summary" }}
            </button>
            <button class="link-btn danger" :class="{ armed: armedProjDelete }" @click="deleteProject">
              {{ armedProjDelete ? "Click again to delete" : "Delete project" }}
            </button>
          </span>
        </nav>

        <h1 class="title">
          <input
            v-if="renaming"
            ref="nameInput"
            v-live-value="active.name || active.slug"
            class="name-in"
            :maxlength="NAME_MAX"
            aria-label="Project name"
            @keydown.enter.prevent="saveName"
            @keydown.esc="renaming = false"
            @blur="saveName"
          />
          <button v-else class="name-btn" title="Rename. The slug stays the same." @click="startRename">
            {{ active.name || active.slug }}
          </button>
          <span v-if="active.name && active.name !== active.slug" class="slug" title="Slug, as used by trk -p">
            {{ active.slug }}
          </span>
          <span class="ver" :title="versionTitle">
            <input
              v-live-value="active.version"
              placeholder="v0.1.0"
              aria-label="Current version"
              @change="patchVersion($event)"
              @keydown.enter="($event.target as HTMLInputElement).blur()"
            />
          </span>
        </h1>
        <div class="meta mono">
          <RepoLink :repo="active.repo" />
          <span v-if="active.host">{{ active.host }}</span>
          <span :title="active.updated_at">updated {{ ago(active.updated_at) }}</span>
        </div>

        <div class="focus" :class="{ unset: !focusDraft }">
          <div class="focus-k">
            <label for="focus-input">Focus</label>
            <span class="focus-r">
              <span v-if="focusState">{{ focusState === "saving" ? "saving…" : "saved" }}</span>
              <span v-else>agents read this first</span>
              <button v-if="focusDraft" class="link-btn" @click="clearFocus">Clear</button>
            </span>
          </div>
          <input
            id="focus-input"
            v-model="focusDraft"
            type="text"
            placeholder="Pin one directive for the agents…"
            @input="onFocusInput"
            @keydown.enter="saveFocus()"
            @blur="saveFocus()"
          />
        </div>

        <div class="stats">
          <ProgressBar
            :total="active.stats.total"
            :done="active.stats.done"
            :wip="active.stats.wip"
            :blocked="active.stats.blocked"
            :height="6"
          />
          <span class="stats-t">
            <b>{{ active.stats.pct }}%</b>
            <span>{{ active.stats.done }} of {{ active.stats.total }} done</span>
            <span v-if="active.stats.wip" class="c-copper">{{ active.stats.wip }} in flight</span>
            <span v-if="active.stats.blocked" class="c-red">{{ active.stats.blocked }} blocked</span>
            <span v-if="active.stats.open_bugs">{{ active.stats.open_bugs }} bug{{ active.stats.open_bugs === 1 ? "" : "s" }}</span>
          </span>
        </div>

        <p class="sum" :class="{ none: !active.summary }">
          {{ active.summary || "No summary yet. Refresh summary writes one from the open items." }}
        </p>

        <section v-if="goals.length && filter !== 'goals'" class="goals">
          <h2 class="sec-h">Goals <span class="n">{{ goals.length }}</span></h2>
          <div class="goal-grid">
            <button
              v-for="{ g, done, total, wip, blocked, pct } in goals"
              :key="g.id"
              class="goal"
              :class="{ complete: total && done === total }"
              title="Show in Goals view"
              @click="openProject(active.slug, g.id)"
            >
              <span class="goal-top">
                <span class="goal-t">{{ g.title }}</span>
                <span class="goal-pct mono">{{ pct }}%</span>
              </span>
              <ProgressBar :total="total" :done="done" :wip="wip" :blocked="blocked" />
              <span class="goal-foot mono">
                #{{ g.id }} · {{ g.status }} · {{ total ? `${done} of ${total} done` : "no children yet" }}
              </span>
            </button>
          </div>
        </section>

        <div class="toolbar">
          <div class="filters" role="tablist">
            <button
              v-for="[k, label, t] in FILTERS"
              :key="k"
              class="f"
              role="tab"
              :aria-selected="filter === k"
              :class="{ on: filter === k }"
              @click="filter = k"
            >
              <TypeIcon v-if="t" :type="t" class="f-ic" :class="`type-${t}`" />{{ label }}<span class="f-n mono">{{ filterCounts[k] }}</span>
            </button>
          </div>
          <label class="chk group-chk" title="List tasks under their feature">
            <input v-model="groupByFeature" type="checkbox" /> Group by feature
          </label>
          <div class="search-wrap">
            <input v-model="search" type="text" class="search" placeholder="Filter items" aria-label="Filter items" />
            <button v-if="search" class="search-x" title="Clear" aria-label="Clear filter" @click="search = ''">×</button>
          </div>
          <button class="btn btn-primary" @click="composerOpen = !composerOpen">
            {{ composerOpen ? "Close" : "Add item" }}
          </button>
        </div>

        <form v-if="composerOpen" class="composer" @submit.prevent="createItem">
          <h2 class="sec-h">New item</h2>
          <div class="stack">
            <input v-model="draft.title" type="text" placeholder="Short, clear title" aria-label="Title" autofocus />
            <textarea
              v-model="draft.body"
              class="body-in"
              placeholder="Optional details, or what done looks like"
              aria-label="Details"
            ></textarea>
          </div>
          <div class="fld"><span>Type</span>
            <TypePicker v-model="draft.item_type" />
          </div>
          <div class="form-grid">
            <label class="fld"><span>Status</span>
              <select v-model="draft.status">
                <option v-for="s in STATUSES" :key="s" :value="s">{{ s }}</option>
              </select>
            </label>
            <label class="fld"><span>Priority</span>
              <select v-model="draft.priority">
                <option v-for="p in PRIORITIES" :key="p" :value="p">
                  {{ p.toUpperCase() }} ({{ PRI_LABEL[p] }})
                </option>
              </select>
            </label>
            <div class="fld fld-wide"><span>Parent</span>
              <ItemPicker v-model="draft.parent_id" :items="parentCandidates" none="None" label="Parent" />
            </div>
          </div>
          <div class="composer-foot">
            <label class="chk">
              <input v-model="draft.blocks" type="checkbox" :disabled="draft.parent_id == null" />
              Blocks the selected parent
            </label>
            <div class="row">
              <button type="button" class="btn" @click="composerOpen = false">Cancel</button>
              <button class="btn btn-primary" :disabled="savingItem">{{ savingItem ? "Saving…" : "Save item" }}</button>
            </div>
          </div>
        </form>

        <div v-if="loadingItems" class="group skeletons">
          <div v-for="n in 4" :key="n" class="skel"></div>
        </div>
        <template v-else>
          <section v-for="s in looseSections" :key="s.title" class="bucket">
            <h2 class="sec-h">{{ s.title }} <span class="n">{{ s.fams.length + s.list.length }}</span></h2>
            <template v-for="p in s.parts" :key="p.key">
            <button
              v-if="p.key"
              type="button"
              class="rel-h"
              :class="p.key === 'main' || p.key === 'earlier' ? `rel-${p.key}` : 'rel-v'"
              :aria-expanded="partOpen(s.parts, p)"
              @click="togglePart(p)"
            >
              <span class="chev" :class="{ open: partOpen(s.parts, p) }">▸</span>
              <span class="rel-tag mono">{{ p.key }}</span>
              <span class="n mono">{{ p.fams.length + p.list.length }}</span>
              <span class="rel-hint">{{ partHint(p) }}</span>
            </button>
            <div v-if="!p.key || partOpen(s.parts, p)" class="group" :class="{ 'rel-main-group': p.key === 'main' }">
              <div v-for="fam in p.fams" :key="fam.f.id" class="fam">
                <ItemCard
                  :item="fam.f"
                  :by-id="byId"
                  :project-items="items"
                  :highlight="fam.f.id === highlightId"
                  @changed="refresh"
                  @jump="(id) => openProject(activeSlug, id)"
                />
                <button
                  class="fam-bar mono"
                  :aria-expanded="!isFolded(fam.f)"
                  :disabled="!fam.kids.length"
                  :title="isFolded(fam.f) ? 'Show tasks' : 'Hide tasks'"
                  @click="toggleFold(fam.f)"
                >
                  <span class="chev" :class="{ open: !isFolded(fam.f) }">▸</span>
                  <span>{{ fam.all }} item{{ fam.all === 1 ? "" : "s" }}<template v-if="fam.kids.length !== fam.all"> · {{ fam.kids.length }} shown</template></span>
                  <ProgressBar class="fam-pb" :total="fam.total" :done="fam.done" :wip="fam.wip" :blocked="fam.blocked" />
                  <span>{{ fam.done }}/{{ fam.total }} done</span>
                  <span v-if="fam.blocked" class="c-red">{{ fam.blocked }} blocked</span>
                </button>
                <div v-if="!isFolded(fam.f) && fam.kids.length" class="kids">
                  <ItemCard
                    v-for="i in fam.kids"
                    :key="i.id"
                    :item="i"
                    :by-id="byId"
                    :project-items="items"
                    :highlight="i.id === highlightId"
                    nested
                    @changed="refresh"
                    @jump="(id) => openProject(activeSlug, id)"
                  />
                </div>
              </div>
              <ItemCard
                v-for="i in p.list"
                :key="i.id"
                :item="i"
                :by-id="byId"
                :project-items="items"
                :highlight="i.id === highlightId"
                @changed="refresh"
                @jump="(id) => openProject(activeSlug, id)"
              />
            </div>
            </template>
          </section>
          <div v-if="!items.length" class="empty-state">
            <strong>No items yet.</strong>
            <span class="muted">Add one above{{ railOpen ? ", or paste rough notes into the box on the right" : "" }}.</span>
          </div>
          <div v-else-if="!sections.length && !families.length" class="empty-state">
            <strong>Nothing matches.</strong>
            <span class="muted">Try another filter or clear the search.</span>
            <button class="btn btn-xs" @click="(filter = 'all'), (search = '')">Reset filters</button>
          </div>
        </template>
      </div>
    </main>

    <!-- ===== Right ===== -->
    <aside v-if="!onOverview && !onSettings && active && railOpen" class="col right">
      <DraftStudio
        :slug="active.slug"
        :project-name="active.name || active.slug"
        :parents="parentCandidates"
        @changed="refresh"
      />

      <section>
        <h3 class="sec-h spread">
          What agents read
          <span class="aside">trk brief · <button class="link-btn copy" :disabled="!brief" @click="copyBrief">Copy</button></span>
        </h3>
        <template v-if="brief">
          <pre class="brief"><template v-for="(l, n) in briefLines" :key="n"><b v-if="l.k">{{ l.k }}</b>{{ l.v }}{{ "\n" }}</template></pre>
          <div v-if="brief.approx_tokens" class="tok mono">
            ~{{ brief.approx_tokens }} tokens · {{ (brief.typical_json_tokens / brief.approx_tokens).toFixed(1) }}× smaller than the JSON
          </div>
        </template>
        <div v-else class="skel skel-brief"></div>
      </section>
    </aside>
  </div>

  <div v-if="toastState.msg" :key="toastState.n" class="toast" :class="{ error: toastState.error }">{{ toastState.msg }}</div>
</template>

<style scoped>
.center-screen { min-height: 100vh; display: grid; place-items: center; padding: 20px; }
.offline { width: 400px; max-width: 100%; display: flex; flex-direction: column; gap: 10px; align-items: flex-start; font-size: 13px; }
.offline h1 { font: 700 30px/1.1 var(--display); letter-spacing: -0.025em; }
.offline .btn { margin-top: 6px; }

.page { max-width: 1040px; }

/* Breadcrumb + project actions */
.crumbs { display: flex; justify-content: space-between; align-items: baseline; gap: 6px 16px; flex-wrap: wrap; font-size: 13px; color: var(--faint); }
.crumbs .link-btn { color: var(--faint); }
.sep { margin: 0 6px; }
.cur { color: var(--muted); }
.acts { display: flex; gap: 16px; }

/* Header */
.title { font: 700 36px/1.05 var(--display); letter-spacing: -0.03em; margin: 16px 0 6px; display: flex; align-items: center; gap: 6px 12px; flex-wrap: wrap; }
.name-btn, .name-in {
  font: inherit; letter-spacing: inherit; color: var(--text); background: transparent; padding: 0;
  border: none; border-bottom: 2px solid transparent; border-radius: 0; max-width: 100%;
}
.name-btn { cursor: text; text-align: left; transition: border-color 0.12s; }
.name-btn:hover { border-bottom-color: var(--line-hi); }
.name-in { field-sizing: content; min-width: 6ch; outline: none; border-bottom-color: var(--copper); }
@supports not (field-sizing: content) { .name-in { width: 16ch; } }
.slug { font: 500 12.5px var(--mono); letter-spacing: 0; color: var(--faint); }
.ver {
  display: inline-flex; align-items: center; gap: 6px; border: 1px solid var(--line-hi); border-radius: 99px; padding: 3px 11px;
  font: 500 12.5px var(--mono); letter-spacing: 0; color: var(--faint);
}
.ver:hover, .ver:focus-within { border-color: var(--muted); }
.ver input { field-sizing: content; min-width: 4ch; padding: 0; border: none; background: transparent; outline: none; font: inherit; color: var(--muted); }
.ver input:focus { color: var(--text); }
@supports not (field-sizing: content) { .ver input { width: 8ch; } }
.meta { display: flex; flex-wrap: wrap; gap: 0 2px; font-size: 12.5px; color: var(--faint); }
.meta > * + *::before { content: "·"; margin: 0 8px; }

.focus { margin: 20px 0 18px; background: var(--copper-dim); border: 1px solid transparent; border-radius: 14px; padding: 13px 18px 14px; transition: border-color 0.15s; }
.focus:focus-within { border-color: rgba(232, 146, 74, 0.4); }
.focus.unset { background: transparent; border: 1px dashed var(--line-hi); }
.focus.unset:focus-within { border-color: var(--muted); }
.focus-k { display: flex; justify-content: space-between; align-items: baseline; gap: 12px; font-size: 12.5px; color: var(--muted); }
.focus-k label { font-weight: 600; color: var(--copper); }
.focus.unset .focus-k label { color: var(--muted); }
.focus-r { display: flex; gap: 12px; align-items: baseline; }
.focus-r .link-btn { font-size: 12.5px; }
.focus input {
  display: block; margin-top: 3px; padding: 0; border: none; border-radius: 0; background: transparent;
  font: 500 19px/1.3 var(--display); letter-spacing: -0.012em; text-overflow: ellipsis;
}
.focus input::placeholder { color: var(--faint); font-weight: 400; }

.stats { display: grid; grid-template-columns: minmax(120px, 1fr) auto; gap: 8px 16px; align-items: center; font-size: 13px; color: var(--muted); }
.stats-t b { color: var(--text); font-weight: 600; }
.stats-t > * + *::before { content: " · "; color: var(--faint); }
.sum { color: var(--muted); max-width: 68ch; margin: 14px 0 22px; line-height: 1.55; white-space: pre-wrap; }
.sum.none { color: var(--faint); }
@media (max-width: 640px) { .title { font-size: 30px; } .stats { grid-template-columns: minmax(0, 1fr); } }

/* Goals */
.goals { margin-bottom: 22px; }
.goals .sec-h { margin-bottom: 8px; }
.goal-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(230px, 1fr)); gap: 12px; }
.goal {
  display: flex; flex-direction: column; gap: 8px; text-align: left; cursor: pointer;
  background: var(--panel); border: 1px solid var(--line); border-radius: 14px; padding: 12px 14px;
  transition: border-color 0.12s;
}
.goal:hover { border-color: var(--line-hi); }
.goal-top { display: flex; justify-content: space-between; align-items: baseline; gap: 10px; }
.goal-t { font-weight: 500; overflow: hidden; display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical; }
.goal-pct { font-size: 12px; color: var(--muted); }
.goal.complete .goal-pct { color: var(--sage); }
.goal-foot { font-size: 12px; color: var(--faint); }

/* Toolbar */
.toolbar {
  position: sticky; top: 0; z-index: 5; background: var(--bg); border-top: 1px solid var(--line);
  display: flex; align-items: center; gap: 10px; flex-wrap: wrap; padding: 10px 0;
}
.filters { display: flex; gap: 2px; flex-wrap: wrap; margin-right: auto; }
.f { background: transparent; border: none; padding: 5px 10px; border-radius: 8px; color: var(--muted); font-size: 13px; cursor: pointer; }
.f:hover { color: var(--text); }
.f.on { background: var(--card); color: var(--text); }
.f-ic { color: var(--tc); margin-right: 5px; vertical-align: -1px; }
.f-n { font-size: 11px; color: var(--faint); margin-left: 5px; }
.search-wrap { position: relative; }
.search { width: 170px; padding-right: 26px; }
.search-x { position: absolute; right: 6px; top: 50%; transform: translateY(-50%); background: none; border: none; color: var(--muted); cursor: pointer; font-size: 15px; line-height: 1; padding: 2px 4px; }

/* Composer */
.composer { background: var(--panel); border: 1px solid var(--line-hi); border-radius: 14px; padding: 16px; margin-top: 4px; display: flex; flex-direction: column; gap: 12px; --field: var(--bg); }
.fld { display: flex; flex-direction: column; gap: 4px; }
.fld > span { font-size: 12.5px; color: var(--muted); }
.fld-wide { grid-column: span 2; }
.body-in { min-height: 64px; }
.composer-foot { display: flex; justify-content: space-between; align-items: center; gap: 10px; flex-wrap: wrap; }
.chk { font-size: 13px; color: var(--muted); display: flex; align-items: center; gap: 7px; }

/* Lists */
.bucket .sec-h { margin: 22px 0 8px; }

/* Done split by release: main (unreleased), one part per tag, then earlier. */
.rel-h {
  display: flex; align-items: center; gap: 8px; width: 100%; margin: 10px 0 6px; padding: 4px 2px;
  background: none; border: none; color: var(--faint); font-size: 12px; cursor: pointer; text-align: left;
}
.rel-h:hover { color: var(--text); }
.rel-tag { font-size: 12px; font-weight: 600; padding: 1px 8px; border-radius: 999px; border: 1px solid var(--line-hi); color: var(--muted); }
.rel-main .rel-tag { color: var(--copper); background: var(--copper-dim); border: 1px dashed var(--copper); }
.rel-v .rel-tag { color: var(--sage); border-color: color-mix(in srgb, var(--sage) 45%, transparent); background: color-mix(in srgb, var(--sage) 11%, transparent); }
.rel-h .n { color: var(--faint); }
.rel-hint { margin-left: auto; }
.rel-main-group { box-shadow: inset 2px 0 0 var(--copper); }
.empty-state { display: flex; flex-direction: column; align-items: flex-start; gap: 6px; margin-top: 22px; border: 1px dashed var(--line-hi); border-radius: 14px; padding: 22px; }

/* Feature families: the feature card, a fold bar with progress, then its items indented. */
.fam + .fam { border-top: 1px solid var(--line); }
.fam-bar {
  display: flex; align-items: center; gap: 10px; width: 100%; padding: 6px 16px 8px 36px;
  background: none; border: none; color: var(--faint); font-size: 12px; cursor: pointer; text-align: left;
}
.fam-bar:hover:not(:disabled) { color: var(--text); }
.fam-bar:disabled { cursor: default; }
.fam-pb { width: 120px; flex: none; }
.chev { display: inline-block; transition: transform 0.12s; }
.chev.open { transform: rotate(90deg); }
.kids { border-top: 1px solid var(--line); background: var(--bg); }
.group-chk { white-space: nowrap; font-size: 13px; color: var(--muted); }
.skeletons { margin-top: 22px; }
.skel { height: 62px; background: linear-gradient(90deg, var(--panel) 0%, var(--card) 50%, var(--panel) 100%) 0 0 / 200% 100%; animation: shimmer 1.2s linear infinite; }
.skel + .skel { border-top: 1px solid var(--line); }
.skel-brief { height: 180px; margin-top: 10px; border: 1px solid var(--line); border-radius: 12px; }
@keyframes shimmer { to { background-position: -200% 0; } }
@media (prefers-reduced-motion: reduce) { .skel { animation: none; } }

/* Right column */
.copy { font: inherit; }
pre.brief {
  margin-top: 10px; background: var(--well); border: 1px solid var(--line); border-radius: 12px; padding: 14px;
  font: 12px/1.65 var(--mono); color: #d9d1c6; white-space: pre-wrap; overflow-wrap: anywhere;
  max-height: 60vh; overflow: auto;
}
pre.brief b { color: var(--copper); font-weight: 500; }
.tok { font-size: 12px; color: var(--faint); margin-top: 8px; }
</style>
