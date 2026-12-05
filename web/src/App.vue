<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, reactive, ref, watch } from "vue";
import { startLive, stopLive } from "./live";
import { ago, api, auth, toast, toastError, toastState } from "./api";
import {
  ITEM_TYPES,
  PRIORITIES,
  STATUSES,
  type BriefResponse,
  type ItemDto,
  type ItemType,
  type Priority,
  type ProjectDto,
  type Status,
} from "./types";
import LoginGate from "./components/LoginGate.vue";
import ProjectRail from "./components/ProjectRail.vue";
import ItemCard from "./components/ItemCard.vue";
import DraftStudio from "./components/DraftStudio.vue";
import OverviewPanel from "./components/OverviewPanel.vue";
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

// ---------- view: fleet overview vs. a single project ----------
type View = "overview" | "project";
const view = ref<View>(store.get("trk.view") === "project" ? "project" : "overview");
watch(view, (v) => store.set("trk.view", v));
const onOverview = computed(() => view.value === "overview" || !active.value);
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
  if (byId.value.get(id)?.item_type === "goal") filter.value = "goals"; // goals only list under the Goals filter
  clearTimeout(highlightTimer);
  highlightTimer = setTimeout(() => (highlightId.value = null), 2600);
}

// "g o" → overview, "g p" → last project. Ignored while typing.
let gPressed = 0;
function onKey(e: KeyboardEvent) {
  const t = e.target as HTMLElement | null;
  if (e.metaKey || e.ctrlKey || e.altKey || t?.closest("input, textarea, select, [contenteditable]")) return;
  if (e.key === "g") return void (gPressed = Date.now());
  if (Date.now() - gPressed > 900) return;
  gPressed = 0;
  if (e.key === "o") showOverview();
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

async function patchVersion(field: "version" | "next_version", ev: Event) {
  const p = active.value;
  const el = ev.target as HTMLInputElement;
  const v = el.value.trim();
  if (!p || !v || v === p[field]) return void (el.value = p?.[field] ?? "");
  try {
    replaceProject(await api.patchProject(p.slug, { [field]: v }));
    toast(`${p.slug} ${field.replace("_", " ")} → ${v}`);
    loadBrief();
  } catch (e) {
    el.value = p[field];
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
      total++;
      if (c.status === "done") done++;
      else if (c.status === "wip") wip++;
      else if (c.status === "blocked") blocked++;
      walk(c.id);
    }
  };
  walk(id);
  return { done, total, wip, blocked, pct: total ? Math.round((done / total) * 100) : 0 };
}

const goals = computed(() => items.value.filter((i) => i.item_type === "goal").map((g) => ({ g, ...progress(g.id) })));
const parentCandidates = computed(() => items.value.filter((i) => i.item_type === "goal" || i.item_type === "feature"));

// ---------- filters + sections ----------
type Filter = "all" | "bugs" | "wip" | "missing" | "goals" | "done";
const FILTERS: [Filter, string][] = [
  ["all", "All"],
  ["bugs", "Bugs"],
  ["wip", "WIP / Blocked"],
  ["missing", "Missing"],
  ["goals", "Goals"],
  ["done", "Done"],
];
const filter = ref<Filter>("all");
const search = ref("");
const PRI_RANK: Record<Priority, number> = { p1: 0, p2: 1, p3: 2 };
const PRI_LABEL: Record<Priority, string> = { p1: "High", p2: "Normal", p3: "Low" };

function matches(i: ItemDto, f: Filter) {
  if (f === "bugs") return i.item_type === "bug" && i.status !== "done";
  if (f === "wip") return i.status === "wip" || i.status === "blocked";
  if (f === "missing") return i.status === "todo" || i.status === "idea";
  if (f === "goals") return i.item_type === "goal";
  if (f === "done") return i.status === "done";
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

const sections = computed(() => {
  const v = visible.value;
  if (filter.value === "goals") return [{ title: "Roadmap Goals", tone: "goal", list: v }];
  const notGoal = (i: ItemDto) => i.item_type !== "goal";
  return [
    { title: "Bugs to Tackle", tone: "red", list: v.filter((i) => i.item_type === "bug" && i.status !== "done") },
    {
      title: "In Progress & Blocked",
      tone: "copper",
      list: v.filter((i) => (i.status === "wip" || i.status === "blocked") && i.item_type !== "bug" && notGoal(i)),
    },
    {
      title: "Missing & Future Roadmap",
      tone: "muted",
      list: v.filter((i) => (i.status === "todo" || i.status === "idea") && i.item_type !== "bug" && notGoal(i)),
    },
    { title: "Shipped / Done", tone: "sage", list: v.filter((i) => i.status === "done" && notGoal(i)) },
  ].filter((s) => s.list.length);
});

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
    <div class="offline-card">
      <div class="sec-h" style="color: var(--red)">Backend unreachable</div>
      <p class="mono">{{ bootError }}</p>
      <p class="muted">Start the tracker server on <span class="mono">127.0.0.1:8080</span>, then retry.</p>
      <button class="btn btn-primary" @click="boot">Retry</button>
    </div>
  </div>

  <LoginGate v-else-if="showGate" @unlocked="auth.authenticated = true" />

  <div v-else class="app" :class="{ 'is-overview': onOverview }">
    <ProjectRail
      ref="rail"
      :projects="projects"
      :active-slug="activeSlug"
      :overview="onOverview"
      :show-lock="auth.required && auth.authenticated"
      :loading="loadingProjects"
      @select="openProject($event)"
      @overview="showOverview"
      @created="onProjectCreated"
      @lock="lock"
    />

    <!-- ===== Overview (spans center + right) ===== -->
    <main v-if="onOverview" class="col mid">
      <OverviewPanel
        :projects="projects"
        :stamp="overviewStamp"
        @open="(slug, id) => openProject(slug, id)"
        @new-project="rail?.openForm()"
      />
    </main>

    <!-- ===== Center ===== -->
    <main v-else-if="active" class="col mid">
      <nav class="crumbs">
        <button class="crumb-link" @click="showOverview">← Overview</button>
        <span class="muted">/</span>
        <span class="crumb-cur">{{ active.name || active.slug }}</span>
      </nav>

      <div class="hero">
        <div class="hero-top">
          <div class="hero-id">
            <h1>
              <span class="h-name">{{ active.name || active.slug }}</span>
              <span class="ver-edit" title="Edit shipped and target version (Enter to save)">
                <input
                  class="v-cur"
                  v-live-value="active.version"
                  placeholder="v0.1.0"
                  aria-label="Current version"
                  @change="patchVersion('version', $event)"
                  @keydown.enter="($event.target as HTMLInputElement).blur()"
                />
                <span class="muted">→</span>
                <input
                  class="v-nxt"
                  v-live-value="active.next_version"
                  placeholder="next"
                  aria-label="Next version"
                  @change="patchVersion('next_version', $event)"
                  @keydown.enter="($event.target as HTMLInputElement).blur()"
                />
              </span>
            </h1>
            <div class="hero-meta">
              <RepoLink :repo="active.repo" />
              <span class="meta-chip mono">host · {{ active.host || "—" }}</span>
              <span class="meta-chip mono" :title="active.updated_at">updated {{ ago(active.updated_at) }}</span>
            </div>
          </div>
          <div class="row">
            <button class="btn btn-xs" :disabled="refreshingSummary" @click="refreshSummary">
              {{ refreshingSummary ? "Summarizing…" : "↻ Refresh AI Summary" }}
            </button>
            <button class="btn btn-xs btn-danger" :class="{ armed: armedProjDelete }" @click="deleteProject">
              {{ armedProjDelete ? "Confirm Delete Project?" : "Delete Project" }}
            </button>
          </div>
        </div>

        <div class="hero-stats">
          <div class="hs-bar">
            <ProgressBar
              :total="active.stats.total"
              :done="active.stats.done"
              :wip="active.stats.wip"
              :blocked="active.stats.blocked"
              :height="7"
            />
          </div>
          <div class="hs-nums mono">
            <span class="hs c-sage"><b>{{ active.stats.pct }}%</b> done</span>
            <span class="hs">{{ active.stats.done }}/{{ active.stats.total }}</span>
            <span class="hs" :class="{ 'c-copper': active.stats.wip }"><b>{{ active.stats.wip }}</b> wip</span>
            <span class="hs" :class="{ 'c-red': active.stats.blocked }"><b>{{ active.stats.blocked }}</b> blocked</span>
            <span class="hs" :class="active.stats.open_bugs ? 'c-red' : 'c-sage'"><b>{{ active.stats.open_bugs }}</b> bug{{ active.stats.open_bugs === 1 ? "" : "s" }}</span>
          </div>
        </div>

        <div class="summary" :class="{ 'summary-empty': !active.summary }">
          <span class="sum-k">AI Summary</span>
          {{ active.summary || "No summary yet. Hit Refresh AI Summary." }}
        </div>

        <div class="focus-bar" :class="{ pinned: focusDraft }">
          <span class="focus-label">◆ Agent Focus</span>
          <input
            v-model="focusDraft"
            type="text"
            placeholder="Pin a directive for agents (printed first in trk brief)…"
            @input="onFocusInput"
            @keydown.enter="saveFocus()"
            @blur="saveFocus()"
          />
          <span v-if="focusState" class="mono focus-state" :class="focusState">
            {{ focusState === "saving" ? "saving…" : "✓ saved" }}
          </span>
          <button v-if="focusDraft" class="btn btn-xs" @click="clearFocus">Clear</button>
        </div>
      </div>

      <div v-if="goals.length && filter !== 'goals'" class="goals-wrap">
        <div class="sec-h bucket-h">Roadmap Goals</div>
        <div class="goals-strip">
          <button
            v-for="{ g, done, total, wip, blocked, pct } in goals"
            :key="g.id"
            class="goal-chip"
            :class="{ complete: total && done === total }"
            title="Show in Goals view"
            @click="openProject(active.slug, g.id)"
          >
            <div class="goal-top">
              <strong><span class="mono muted">#{{ g.id }}</span> {{ g.title }}</strong>
              <span class="mono goal-pct">{{ pct }}%</span>
            </div>
            <ProgressBar :total="total" :done="done" :wip="wip" :blocked="blocked" :height="5" />
            <div class="goal-foot mono muted">
              <span>{{ g.status }}</span>
              <span>{{ total ? `${done}/${total} children done` : "no children yet" }}</span>
            </div>
          </button>
        </div>
      </div>

      <div class="toolbar">
        <div class="pills" role="tablist">
          <button
            v-for="[k, label] in FILTERS"
            :key="k"
            class="pill"
            role="tab"
            :class="{ active: filter === k }"
            @click="filter = k"
          >
            {{ label }}<span class="pill-n mono">{{ filterCounts[k] }}</span>
          </button>
        </div>
        <div class="row">
          <div class="search-wrap">
            <input v-model="search" type="text" class="search" placeholder="Filter items…" aria-label="Filter items" />
            <button v-if="search" class="search-x" title="Clear" @click="search = ''">×</button>
          </div>
          <button class="btn btn-primary" @click="composerOpen = !composerOpen">
            {{ composerOpen ? "Close" : "+ Add Item" }}
          </button>
        </div>
      </div>

      <form v-if="composerOpen" class="composer" @submit.prevent="createItem">
        <div class="composer-h">Add Item to {{ active.name || active.slug }}</div>
        <div class="form-grid">
          <label class="fld"><span>Type</span>
            <select v-model="draft.item_type">
              <option v-for="t in ITEM_TYPES" :key="t" :value="t">{{ t === "goal" ? "goal (roadmap)" : t }}</option>
            </select>
          </label>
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
          <label class="fld"><span>Parent</span>
            <select v-model="draft.parent_id">
              <option :value="null">No parent / link</option>
              <option v-for="c in parentCandidates" :key="c.id" :value="c.id">
                #{{ c.id }} [{{ c.item_type }}] {{ c.title.slice(0, 32) }}
              </option>
            </select>
          </label>
        </div>
        <div class="stack">
          <input v-model="draft.title" type="text" placeholder="Short clear title…" autofocus />
          <textarea v-model="draft.body" class="body-in" placeholder="Optional details or acceptance note for the agent…"></textarea>
        </div>
        <div class="composer-foot">
          <label class="muted chk">
            <input v-model="draft.blocks" type="checkbox" :disabled="draft.parent_id == null" />
            Mark as blocking the selected parent
          </label>
          <div class="row">
            <button type="button" class="btn" @click="composerOpen = false">Cancel</button>
            <button class="btn btn-primary" :disabled="savingItem">{{ savingItem ? "Saving…" : "Save Item" }}</button>
          </div>
        </div>
      </form>

      <div v-if="loadingItems" class="skeletons">
        <div v-for="n in 4" :key="n" class="skel"></div>
      </div>
      <template v-else>
        <section v-for="s in sections" :key="s.title" class="bucket">
          <div class="bucket-h">
            <span class="b-dot" :class="`tone-${s.tone}`"></span>
            <span class="sec-h">{{ s.title }}</span>
            <span class="b-count mono">{{ s.list.length }}</span>
          </div>
          <ItemCard
            v-for="i in s.list"
            :key="i.id"
            :item="i"
            :by-id="byId"
            :project-items="items"
            :highlight="i.id === highlightId"
            @changed="refresh"
          />
        </section>
        <div v-if="!items.length" class="empty-state">
          <strong>No items yet.</strong>
          <span class="muted">Use <b>+ Add Item</b>, or paste rough notes into the Local AI Draft Box on the right.</span>
        </div>
        <div v-else-if="!sections.length" class="empty-state">
          <strong>Nothing matches.</strong>
          <span class="muted">Try another filter or clear the search.</span>
          <button class="btn btn-xs" @click="(filter = 'all'), (search = '')">Reset filters</button>
        </div>
      </template>
    </main>

    <!-- ===== Right ===== -->
    <aside v-if="!onOverview && active" class="col right">
      <DraftStudio
        :slug="active.slug"
        :project-name="active.name || active.slug"
        :parents="parentCandidates"
        @changed="refresh"
      />

      <div class="box">
        <div class="sec-row tight">
          <span class="sec-h">Live Agent Brief <span class="mono muted">trk brief</span></span>
          <button class="btn btn-xs" :disabled="!brief" @click="copyBrief">Copy brief</button>
        </div>
        <template v-if="brief">
          <div class="token-compare">
            <div class="tc-box good">
              <div class="tc-label">trk brief</div>
              <div class="tc-num" style="color: var(--sage)">~{{ brief.approx_tokens }}<small> tok</small></div>
            </div>
            <div class="tc-box bad">
              <div class="tc-label">Typical JSON API</div>
              <div class="tc-num" style="color: var(--red)">~{{ brief.typical_json_tokens }}<small> tok</small></div>
            </div>
          </div>
          <div v-if="brief.approx_tokens" class="mono muted ratio">
            <b class="c-sage">{{ (brief.typical_json_tokens / brief.approx_tokens).toFixed(1) }}×</b> fewer tokens · updates live as you steer
          </div>
          <pre class="brief">{{ brief.text }}</pre>
        </template>
        <div v-else class="skel skel-brief"></div>
      </div>
    </aside>
  </div>

  <div v-if="toastState.msg" :key="toastState.n" class="toast" :class="{ error: toastState.error }">{{ toastState.msg }}</div>
</template>

<style scoped>
.center-screen { min-height: 100vh; display: grid; place-items: center; padding: 20px; }
.offline-card {
  width: 380px; max-width: 100%; background: var(--panel); border: 1px solid rgba(248, 113, 113, 0.4); border-radius: 12px;
  padding: 20px; display: flex; flex-direction: column; gap: 10px; align-items: flex-start; font-size: 12.5px;
}
.c-sage { color: var(--sage); }
.c-red { color: var(--red); }
.c-copper { color: var(--copper); }

/* Breadcrumb */
.crumbs { display: flex; align-items: center; gap: 7px; font-size: 12px; margin-bottom: 10px; }
.crumb-link { background: none; border: none; color: var(--muted); cursor: pointer; padding: 2px 0; font-size: 12px; }
.crumb-link:hover { color: var(--copper); }
.crumb-cur { color: var(--text); font-weight: 600; }

/* Hero */
.hero {
  background: var(--panel); border: 1px solid var(--line); border-radius: 14px; padding: 16px 18px; margin-bottom: 16px;
  box-shadow: var(--shadow-sm);
}
.hero-top { display: flex; justify-content: space-between; align-items: flex-start; gap: 12px; flex-wrap: wrap; margin-bottom: 14px; }
.hero-id { min-width: 0; }
.hero h1 { font-size: 22px; letter-spacing: -0.01em; display: flex; align-items: center; gap: 10px; flex-wrap: wrap; }
.hero-meta { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; margin-top: 6px; }
.meta-chip { font-size: 11px; color: var(--muted); padding: 1px 7px; border: 1px solid var(--line); border-radius: 99px; }
.ver-edit {
  display: inline-flex; align-items: center; gap: 5px; background: var(--bg); border: 1px solid var(--line);
  padding: 3px 8px; border-radius: 7px; font-size: 12px; font-weight: 400;
}
.ver-edit:hover { border-color: var(--line-hi); }
.ver-edit input { width: 70px; padding: 1px 4px; border: none; background: transparent; font-family: var(--mono); font-size: 12px; outline: none; }
.ver-edit input:focus { background: var(--card); border-radius: 4px; }
.ver-edit input.v-cur { color: var(--sage); font-weight: 700; }
.ver-edit input.v-nxt { color: var(--blue); }

.hero-stats { display: flex; align-items: center; gap: 14px; flex-wrap: wrap; margin-bottom: 14px; }
.hs-bar { flex: 1 1 220px; }
.hs-nums { display: flex; gap: 12px; font-size: 11.5px; color: var(--muted); flex-wrap: wrap; }
.hs b { font-weight: 700; }

.summary { color: #d6d0c7; line-height: 1.55; font-size: 13px; white-space: pre-wrap; }
.summary-empty { color: var(--muted); font-style: italic; }
.sum-k {
  display: inline-block; font-style: normal; font-size: 9.5px; font-weight: 800; letter-spacing: 0.1em; text-transform: uppercase;
  color: var(--muted); border: 1px solid var(--line-hi); border-radius: 4px; padding: 0 5px; margin-right: 6px; vertical-align: 1px;
}

.focus-bar {
  margin-top: 14px; background: rgba(224, 142, 69, 0.05); border: 1px dashed rgba(224, 142, 69, 0.4);
  border-radius: 10px; padding: 9px 11px; display: flex; align-items: center; gap: 8px; transition: 0.15s;
}
.focus-bar.pinned { background: rgba(224, 142, 69, 0.1); border-style: solid; border-color: rgba(224, 142, 69, 0.55); }
.focus-bar:focus-within { border-color: var(--copper); box-shadow: 0 0 0 3px rgba(224, 142, 69, 0.12); }
.focus-label { font-size: 10.5px; text-transform: uppercase; letter-spacing: 0.08em; font-weight: 800; color: var(--copper); white-space: nowrap; }
.focus-bar input { background: transparent; border: none; padding: 2px 4px; font-size: 13.5px; color: #fff; font-weight: 500; }
.focus-bar input:focus { border: none; }
.focus-bar input::placeholder { color: rgba(224, 142, 69, 0.55); font-weight: 400; }
.focus-state { font-size: 10.5px; color: var(--muted); white-space: nowrap; }
.focus-state.saved { color: var(--sage); }

/* Goals */
.goals-wrap { margin-bottom: 18px; }
.goals-strip { display: grid; grid-template-columns: repeat(auto-fill, minmax(230px, 1fr)); gap: 10px; }
.goal-chip {
  text-align: left; color: var(--text); cursor: pointer; display: flex; flex-direction: column; gap: 7px;
  background: var(--panel); border: 1px solid var(--line); border-left: 3px solid var(--purple);
  border-radius: 10px; padding: 10px 12px; transition: border-color 0.12s;
}
.goal-chip:hover { border-color: var(--line-hi); border-left-color: var(--purple); }
.goal-chip.complete { border-left-color: var(--sage); }
.goal-top { display: flex; justify-content: space-between; gap: 8px; font-size: 12.5px; }
.goal-top strong { overflow: hidden; text-overflow: ellipsis; display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical; }
.goal-pct { color: var(--sage); font-weight: 700; font-size: 12px; }
.goal-foot { font-size: 10.5px; display: flex; justify-content: space-between; }

/* Toolbar + composer */
.toolbar {
  display: flex; justify-content: space-between; align-items: center; gap: 8px; flex-wrap: wrap; margin-bottom: 14px;
  position: sticky; top: 0; z-index: 5; background: var(--bg); padding: 10px 0; border-bottom: 1px solid var(--line);
}
.pills { display: flex; gap: 5px; flex-wrap: wrap; }
.pill {
  background: var(--panel); border: 1px solid var(--line); color: var(--muted); padding: 4px 6px 4px 11px;
  border-radius: 99px; font-size: 12px; cursor: pointer; display: inline-flex; align-items: center; gap: 6px;
}
.pill:hover { color: var(--text); border-color: var(--line-hi); }
.pill.active { border-color: var(--copper); color: var(--text); background: var(--copper-dim); }
.pill-n { font-size: 10px; min-width: 18px; text-align: center; padding: 0 4px; border-radius: 99px; background: var(--card); }
.pill.active .pill-n { background: rgba(224, 142, 69, 0.25); color: var(--copper); }
.search-wrap { position: relative; }
.search { width: 190px; padding-right: 24px; }
.search-x { position: absolute; right: 6px; top: 50%; transform: translateY(-50%); background: none; border: none; color: var(--muted); cursor: pointer; font-size: 14px; }
.composer {
  background: var(--panel); border: 1px solid var(--copper); border-radius: 12px; padding: 14px; margin-bottom: 16px;
  box-shadow: 0 0 0 3px rgba(224, 142, 69, 0.08), var(--shadow-md);
}
.composer-h { font-size: 12px; font-weight: 700; color: var(--copper); margin-bottom: 10px; }
.fld { display: flex; flex-direction: column; gap: 3px; }
.fld > span { font-size: 10px; text-transform: uppercase; letter-spacing: 0.08em; color: var(--muted); font-weight: 700; }
.body-in { min-height: 54px; }
.composer-foot { display: flex; justify-content: space-between; align-items: center; gap: 8px; margin-top: 10px; flex-wrap: wrap; }
.chk { font-size: 12px; display: flex; align-items: center; gap: 6px; }

/* Buckets */
.bucket { margin-bottom: 20px; }
.bucket-h { display: flex; align-items: center; gap: 7px; margin-bottom: 8px; }
.b-dot { width: 7px; height: 7px; border-radius: 50%; background: var(--muted); }
.tone-red { background: var(--red); }
.tone-copper { background: var(--copper); }
.tone-sage { background: var(--sage); }
.tone-goal { background: var(--purple); }
.b-count { font-size: 10.5px; color: var(--muted); border: 1px solid var(--line); border-radius: 99px; padding: 0 6px; }

.empty-state {
  display: flex; flex-direction: column; align-items: flex-start; gap: 6px; font-size: 13px;
  border: 1px dashed var(--line-hi); border-radius: 12px; padding: 22px;
}

.skeletons { display: flex; flex-direction: column; gap: 8px; }
.skel {
  height: 64px; border-radius: 10px; border: 1px solid var(--line);
  background: linear-gradient(90deg, var(--panel) 0%, var(--card) 50%, var(--panel) 100%) 0 0 / 200% 100%;
  animation: shimmer 1.2s linear infinite;
}
.skel-brief { height: 180px; margin-top: 8px; }
@keyframes shimmer { to { background-position: -200% 0; } }

/* Right column */
.tight { margin-bottom: 4px; }
.token-compare { display: grid; grid-template-columns: 1fr 1fr; gap: 8px; margin: 8px 0 6px; }
.tc-box { background: var(--bg); border: 1px solid var(--line); border-radius: 8px; padding: 8px; text-align: center; }
.tc-box.good { border-color: rgba(74, 222, 128, 0.3); }
.tc-box.bad { border-color: rgba(248, 113, 113, 0.25); }
.tc-label { font-size: 10.5px; color: var(--muted); }
.tc-num { font-family: var(--mono); font-size: 18px; font-weight: 700; }
.tc-num small { font-size: 11px; font-weight: 400; color: var(--muted); }
.ratio { font-size: 10.5px; margin-bottom: 8px; text-align: center; }
pre.brief {
  background: #0e0d0c; border: 1px solid var(--line); border-radius: 8px; padding: 10px;
  font-family: var(--mono); font-size: 11.5px; color: #ded7ce; white-space: pre-wrap; word-break: break-word; line-height: 1.5;
  max-height: 60vh; overflow: auto;
}
</style>
