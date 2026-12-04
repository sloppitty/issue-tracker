<script setup lang="ts">
import { computed, onMounted, reactive, ref, watch } from "vue";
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
    if (!showGate.value) await loadProjects();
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
const activeSlug = ref(localStorage.getItem("trk.activeSlug") ?? "");
const active = computed(() => projects.value.find((p) => p.slug === activeSlug.value));
watch(activeSlug, (s) => localStorage.setItem("trk.activeSlug", s));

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
  activeSlug.value = p.slug;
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

/** Re-fetch everything after a mutation: rail stats, items and the live brief. */
async function refresh() {
  try {
    await Promise.all([loadProjects(), loadItems(), loadBrief()]);
  } catch (e) {
    toastError(e);
  }
}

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
    }
  },
);

// Locked (via Lock button or any 401): drop loaded data. Unlocked: boot again.
watch(
  () => auth.authenticated,
  (ok) => {
    if (ok && auth.required) return void boot();
    if (!ok) {
      projects.value = [];
      items.value = [];
      brief.value = null;
    }
  },
);

// ---------- project header actions ----------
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
  const seen = new Set<number>([id]);
  const walk = (pid: number) => {
    for (const c of children.value.get(pid) ?? []) {
      if (seen.has(c.id)) continue;
      seen.add(c.id);
      total++;
      if (c.status === "done") done++;
      walk(c.id);
    }
  };
  walk(id);
  return { done, total, pct: total ? Math.round((done / total) * 100) : 0 };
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

const visible = computed(() => {
  const q = search.value.trim().toLowerCase();
  const f = filter.value;
  return items.value
    .filter((i) => {
      if (q && !`#${i.id} ${i.title} ${i.body}`.toLowerCase().includes(q)) return false;
      if (f === "bugs") return i.item_type === "bug" && i.status !== "done";
      if (f === "wip") return i.status === "wip" || i.status === "blocked";
      if (f === "missing") return i.status === "todo" || i.status === "idea";
      if (f === "goals") return i.item_type === "goal";
      if (f === "done") return i.status === "done";
      return true;
    })
    .sort((a, b) => PRI_RANK[a.priority] - PRI_RANK[b.priority] || a.id - b.id);
});

const sections = computed(() => {
  const v = visible.value;
  if (filter.value === "goals") return [{ title: "Roadmap Goals", list: v }];
  const notGoal = (i: ItemDto) => i.item_type !== "goal";
  return [
    { title: "Bugs to Tackle", list: v.filter((i) => i.item_type === "bug" && i.status !== "done") },
    {
      title: "In Progress & Blocked",
      list: v.filter((i) => (i.status === "wip" || i.status === "blocked") && i.item_type !== "bug" && notGoal(i)),
    },
    {
      title: "Missing & Future Roadmap",
      list: v.filter((i) => (i.status === "todo" || i.status === "idea") && i.item_type !== "bug" && notGoal(i)),
    },
    { title: "Shipped / Done", list: v.filter((i) => i.status === "done" && notGoal(i)) },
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

  <div v-else class="app">
    <ProjectRail
      :projects="projects"
      :active-slug="activeSlug"
      :show-lock="auth.required && auth.authenticated"
      :loading="loadingProjects"
      @select="activeSlug = $event"
      @created="onProjectCreated"
      @lock="lock"
    />

    <!-- ===== Center ===== -->
    <main class="col mid">
      <div v-if="!active" class="empty-center">
        <h2>No project selected</h2>
        <p class="muted">Create a project from the left rail to start steering agents.</p>
      </div>

      <template v-else>
        <div class="hero">
          <div class="hero-top">
            <div>
              <h1>
                <span>{{ active.name || active.slug }}</span>
                <span class="ver-edit" title="Edit shipped and target version (Enter to save)">
                  <input
                    class="v-cur"
                    :value="active.version"
                    placeholder="v0.1.0"
                    @change="patchVersion('version', $event)"
                    @keydown.enter="($event.target as HTMLInputElement).blur()"
                  />
                  <span class="muted">→</span>
                  <input
                    class="v-nxt"
                    :value="active.next_version"
                    placeholder="next"
                    @change="patchVersion('next_version', $event)"
                    @keydown.enter="($event.target as HTMLInputElement).blur()"
                  />
                </span>
              </h1>
              <div class="mono hero-meta">
                {{ active.repo || "no repo" }} · host:{{ active.host || "—" }} · updated {{ ago(active.updated_at) }}
              </div>
            </div>
            <div class="row">
              <button class="btn btn-xs" :disabled="refreshingSummary" @click="refreshSummary">
                {{ refreshingSummary ? "Summarizing…" : "Refresh AI Summary" }}
              </button>
              <button class="btn btn-xs btn-danger" :class="{ armed: armedProjDelete }" @click="deleteProject">
                {{ armedProjDelete ? "Confirm Delete Project?" : "Delete Project" }}
              </button>
            </div>
          </div>

          <div class="summary">{{ active.summary || "No summary yet. Hit Refresh AI Summary." }}</div>

          <div class="focus-bar">
            <span class="focus-label">Agent Focus</span>
            <input
              v-model="focusDraft"
              type="text"
              placeholder="Pin a directive for agents (printed first in trk brief)…"
              @input="onFocusInput"
              @keydown.enter="saveFocus()"
              @blur="saveFocus()"
            />
            <span v-if="focusState" class="mono focus-state">{{ focusState === "saving" ? "saving…" : "saved" }}</span>
            <button v-if="focusDraft" class="btn btn-xs" @click="clearFocus">Clear</button>
          </div>
        </div>

        <div v-if="goals.length && filter !== 'goals'" class="goals-strip">
          <div v-for="{ g, done, total, pct } in goals" :key="g.id" class="goal-chip">
            <div class="goal-top">
              <strong>#{{ g.id }} {{ g.title }}</strong>
              <span class="mono" style="color: var(--sage)">{{ done }}/{{ total }}</span>
            </div>
            <div class="goal-bar"><div class="goal-fill" :style="{ width: pct + '%' }"></div></div>
            <div class="goal-foot muted">
              <span>status: {{ g.status }}</span>
              <span>{{ pct }}% complete</span>
            </div>
          </div>
        </div>

        <div class="toolbar">
          <div class="pills">
            <button
              v-for="[k, label] in FILTERS"
              :key="k"
              class="pill"
              :class="{ active: filter === k }"
              @click="filter = k"
            >
              {{ label }}
            </button>
          </div>
          <div class="row">
            <input v-model="search" type="text" class="search" placeholder="Filter items…" />
            <button class="btn btn-primary" @click="composerOpen = !composerOpen">
              {{ composerOpen ? "Close" : "+ Add Item" }}
            </button>
          </div>
        </div>

        <form v-if="composerOpen" class="composer" @submit.prevent="createItem">
          <div class="composer-h">Add Item to {{ active.name || active.slug }}</div>
          <div class="form-grid">
            <select v-model="draft.item_type">
              <option v-for="t in ITEM_TYPES" :key="t" :value="t">{{ t === "goal" ? "goal (roadmap)" : t }}</option>
            </select>
            <select v-model="draft.status">
              <option v-for="s in STATUSES" :key="s" :value="s">{{ s }}</option>
            </select>
            <select v-model="draft.priority">
              <option v-for="p in PRIORITIES" :key="p" :value="p">
                {{ p.toUpperCase() }} ({{ PRI_LABEL[p] }})
              </option>
            </select>
            <select v-model="draft.parent_id">
              <option :value="null">No parent / link</option>
              <option v-for="c in parentCandidates" :key="c.id" :value="c.id">
                #{{ c.id }} [{{ c.item_type }}] {{ c.title.slice(0, 32) }}
              </option>
            </select>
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

        <div v-if="loadingItems" class="empty">Loading items…</div>
        <template v-else>
          <div v-for="s in sections" :key="s.title" class="bucket">
            <div class="sec-h bucket-h">{{ s.title }} ({{ s.list.length }})</div>
            <ItemCard
              v-for="i in s.list"
              :key="i.id"
              :item="i"
              :by-id="byId"
              :project-items="items"
              @changed="refresh"
            />
          </div>
          <div v-if="!items.length" class="empty">No items yet. Use <b>+ Add Item</b> or the Local AI Draft Box.</div>
          <div v-else-if="!sections.length" class="empty">No items match this filter.</div>
        </template>
      </template>
    </main>

    <!-- ===== Right ===== -->
    <aside class="col right">
      <template v-if="active">
        <DraftStudio
          :slug="active.slug"
          :project-name="active.name || active.slug"
          :parents="parentCandidates"
          @changed="refresh"
        />

        <div class="box">
          <div class="sec-row tight">
            <span class="sec-h">Live Agent Brief (trk brief)</span>
            <button class="btn btn-xs" :disabled="!brief" @click="copyBrief">Copy brief</button>
          </div>
          <template v-if="brief">
            <div class="token-compare">
              <div class="tc-box">
                <div class="tc-label">trk brief</div>
                <div class="tc-num" style="color: var(--sage)">~{{ brief.approx_tokens }} tok</div>
              </div>
              <div class="tc-box">
                <div class="tc-label">Typical JSON API</div>
                <div class="tc-num" style="color: var(--red)">~{{ brief.typical_json_tokens }} tok</div>
              </div>
            </div>
            <div v-if="brief.approx_tokens" class="mono muted ratio">
              {{ (brief.typical_json_tokens / brief.approx_tokens).toFixed(1) }}× fewer tokens · updates live as you steer
            </div>
            <pre class="brief">{{ brief.text }}</pre>
          </template>
          <div v-else class="empty">Loading brief…</div>
        </div>
      </template>
      <div v-else class="empty">Select or create a project to draft items and see its agent brief.</div>
    </aside>
  </div>

  <div v-if="toastState.msg" :key="toastState.n" class="toast" :class="{ error: toastState.error }">{{ toastState.msg }}</div>
</template>

<style scoped>
.center-screen { min-height: 100vh; display: grid; place-items: center; padding: 20px; }
.offline-card {
  width: 380px; background: var(--panel); border: 1px solid rgba(248, 113, 113, 0.4); border-radius: 12px;
  padding: 20px; display: flex; flex-direction: column; gap: 10px; align-items: flex-start; font-size: 12.5px;
}
.empty-center { padding: 40px 20px; display: flex; flex-direction: column; gap: 6px; }
.empty-center h2 { font-size: 18px; }

/* Hero */
.hero { background: var(--panel); border: 1px solid var(--line); border-radius: 12px; padding: 16px 18px; margin-bottom: 14px; }
.hero-top { display: flex; justify-content: space-between; align-items: flex-start; gap: 12px; flex-wrap: wrap; margin-bottom: 10px; }
.hero h1 { font-size: 20px; display: flex; align-items: center; gap: 9px; flex-wrap: wrap; }
.hero-meta { font-size: 11.5px; color: var(--muted); margin-top: 4px; }
.ver-edit {
  display: inline-flex; align-items: center; gap: 5px; background: #121110; border: 1px solid var(--line);
  padding: 3px 8px; border-radius: 7px; font-size: 12px; font-weight: 400;
}
.ver-edit input { width: 70px; padding: 1px 4px; border: none; background: transparent; font-family: var(--mono); font-size: 12px; outline: none; }
.ver-edit input:focus { background: var(--card); border-radius: 4px; }
.ver-edit input.v-cur { color: var(--sage); font-weight: 700; }
.ver-edit input.v-nxt { color: var(--blue); }
.summary { color: #d6d0c7; line-height: 1.5; font-size: 13px; white-space: pre-wrap; }

.focus-bar {
  margin-top: 12px; background: rgba(224, 142, 69, 0.08); border: 1px solid rgba(224, 142, 69, 0.38);
  border-radius: 9px; padding: 9px 11px; display: flex; align-items: center; gap: 8px;
}
.focus-label { font-size: 10.5px; text-transform: uppercase; letter-spacing: 0.08em; font-weight: 800; color: var(--copper); white-space: nowrap; }
.focus-bar input { background: transparent; border: none; padding: 2px 4px; font-size: 13px; color: #fff; font-weight: 500; }
.focus-bar input::placeholder { color: rgba(224, 142, 69, 0.55); font-weight: 400; }
.focus-state { font-size: 10.5px; color: var(--muted); white-space: nowrap; }

/* Goals */
.goals-strip { display: grid; grid-template-columns: repeat(auto-fit, minmax(240px, 1fr)); gap: 10px; margin-bottom: 16px; }
.goal-chip { background: var(--panel); border: 1px solid var(--line); border-radius: 9px; padding: 10px 12px; }
.goal-top { display: flex; justify-content: space-between; gap: 8px; font-size: 12px; }
.goal-bar { height: 5px; background: #2d2824; border-radius: 99px; overflow: hidden; margin: 7px 0 4px; }
.goal-fill { height: 100%; background: var(--sage); transition: width 0.3s; }
.goal-foot { font-size: 11px; display: flex; justify-content: space-between; }

/* Toolbar + composer */
.toolbar { display: flex; justify-content: space-between; align-items: center; gap: 8px; flex-wrap: wrap; margin-bottom: 12px; }
.pills { display: flex; gap: 5px; flex-wrap: wrap; }
.pill { background: var(--panel); border: 1px solid var(--line); color: var(--muted); padding: 4px 10px; border-radius: 99px; font-size: 12px; cursor: pointer; }
.pill:hover { color: var(--text); }
.pill.active { border-color: var(--copper); color: var(--text); background: var(--copper-dim); }
.search { width: 170px; }
.composer { background: var(--panel); border: 1px solid var(--copper); border-radius: 11px; padding: 14px; margin-bottom: 14px; }
.composer-h { font-size: 12px; font-weight: 700; color: var(--copper); margin-bottom: 8px; }
.body-in { min-height: 54px; }
.composer-foot { display: flex; justify-content: space-between; align-items: center; gap: 8px; margin-top: 8px; flex-wrap: wrap; }
.chk { font-size: 12px; display: flex; align-items: center; gap: 6px; }

.bucket { margin-bottom: 18px; }
.bucket-h { margin-bottom: 8px; }

/* Right column */
.tight { margin-bottom: 4px; }
.token-compare { display: grid; grid-template-columns: 1fr 1fr; gap: 8px; margin: 8px 0 6px; }
.tc-box { background: #121110; border: 1px solid var(--line); border-radius: 8px; padding: 8px; text-align: center; }
.tc-label { font-size: 10.5px; color: var(--muted); }
.tc-num { font-family: var(--mono); font-size: 17px; font-weight: 700; }
.ratio { font-size: 10.5px; margin-bottom: 8px; text-align: center; }
pre.brief {
  background: #0e0d0c; border: 1px solid var(--line); border-radius: 8px; padding: 10px;
  font-family: var(--mono); font-size: 11.5px; color: #ded7ce; white-space: pre-wrap; word-break: break-word; line-height: 1.45;
}
</style>
