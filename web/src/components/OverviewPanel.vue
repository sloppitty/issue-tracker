<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { ago, api, toastError } from "../api";
import type { ItemDto, Priority, ProjectDto } from "../types";
import ProgressBar from "./ProgressBar.vue";
import RepoLink from "./RepoLink.vue";

const props = defineProps<{ projects: ProjectDto[]; stamp: number }>();
const emit = defineEmits<{ open: [slug: string, itemId?: number]; "new-project": [] }>();

// ---------- cross-project items ----------
const itemsBySlug = ref<Record<string, ItemDto[]>>({});
const loading = ref(false);
const failed = ref<string[]>([]);
let seq = 0;

async function load() {
  const run = ++seq;
  const slugs = props.projects.map((p) => p.slug);
  if (!slugs.length) return void (itemsBySlug.value = {});
  loading.value = true;
  const res = await Promise.allSettled(slugs.map((s) => api.items(s)));
  if (run !== seq) return; // a newer load superseded this one
  const next: Record<string, ItemDto[]> = {};
  const bad: string[] = [];
  res.forEach((r, i) => (r.status === "fulfilled" ? (next[slugs[i]] = r.value) : bad.push(slugs[i])));
  itemsBySlug.value = next;
  failed.value = bad;
  loading.value = false;
  if (bad.length === slugs.length) toastError((res[0] as PromiseRejectedResult).reason);
}

// Reload when the project list changes shape or App signals a refresh.
watch(
  () => [props.projects.map((p) => `${p.slug}:${p.updated_at}:${p.stats.total}`).join("|"), props.stamp],
  load,
  { immediate: true },
);

const nameOf = computed(() => new Map(props.projects.map((p) => [p.slug, p.name || p.slug])));
const all = computed(() => Object.values(itemsBySlug.value).flat());

// ---------- fleet metrics (from project stats; always available) ----------
const fleet = computed(() => {
  const t = { total: 0, done: 0, wip: 0, blocked: 0, bugs: 0 };
  for (const p of props.projects) {
    t.total += p.stats.total;
    t.done += p.stats.done;
    t.wip += p.stats.wip;
    t.blocked += p.stats.blocked;
    t.bugs += p.stats.open_bugs;
  }
  return { ...t, pct: t.total ? Math.round((t.done / t.total) * 100) : 0 };
});

// ---------- triage ----------
const PRI_RANK: Record<Priority, number> = { p1: 0, p2: 1, p3: 2 };
const byPriThenRecent = (a: ItemDto, b: ItemDto) =>
  PRI_RANK[a.priority] - PRI_RANK[b.priority] || Date.parse(b.updated_at) - Date.parse(a.updated_at);

const attention = computed(() =>
  all.value
    .filter((i) => i.item_type !== "goal" && (i.status === "blocked" || (i.item_type === "bug" && i.status !== "done")))
    .sort((a, b) => Number(b.status === "blocked") - Number(a.status === "blocked") || byPriThenRecent(a, b)),
);
const activeWip = computed(() =>
  all.value
    .filter((i) => i.item_type !== "goal" && i.status === "wip")
    .sort((a, b) => Date.parse(b.updated_at) - Date.parse(a.updated_at)),
);

type Tab = "attention" | "wip";
const tab = ref<Tab>("attention");
const ATT_LIMIT = 12;
const showAllAtt = ref(false);
const attShown = computed(() => (showAllAtt.value ? attention.value : attention.value.slice(0, ATT_LIMIT)));

// ---------- projects grid ----------
type Sort = "attention" | "name" | "progress" | "recent";
const sort = ref<Sort>("attention");
const sorted = computed(() => {
  const list = [...props.projects];
  const s = sort.value;
  if (s === "name") return list.sort((a, b) => (a.name || a.slug).localeCompare(b.name || b.slug));
  if (s === "progress") return list.sort((a, b) => b.stats.pct - a.stats.pct);
  if (s === "recent") return list.sort((a, b) => Date.parse(b.updated_at) - Date.parse(a.updated_at));
  const score = (p: ProjectDto) => p.stats.blocked * 3 + p.stats.open_bugs * 2 + p.stats.wip;
  return list.sort((a, b) => score(b) - score(a) || (a.name || a.slug).localeCompare(b.name || b.slug));
});
</script>

<template>
  <div class="ov">
    <header class="ov-head">
      <div>
        <div class="eyebrow">Fleet</div>
        <h1>All Projects Overview</h1>
        <p class="muted sub">What every agent is working on, what's stuck, and where each project stands.</p>
      </div>
      <button class="btn btn-xs" :disabled="loading" @click="load">{{ loading ? "Refreshing…" : "Refresh" }}</button>
    </header>

    <!-- KPI strip -->
    <section class="kpis">
      <div class="kpi">
        <div class="kpi-label">Projects</div>
        <div class="kpi-num">{{ projects.length }}</div>
        <div class="kpi-sub">{{ fleet.total }} tracked items</div>
      </div>
      <div class="kpi" :class="{ hot: fleet.wip }">
        <div class="kpi-label">Active WIP</div>
        <div class="kpi-num c-copper">{{ fleet.wip }}</div>
        <div class="kpi-sub">in flight now</div>
      </div>
      <div class="kpi" :class="{ alarm: fleet.bugs }">
        <div class="kpi-label">Open Bugs</div>
        <div class="kpi-num" :class="fleet.bugs ? 'c-red' : 'c-sage'">{{ fleet.bugs }}</div>
        <div class="kpi-sub">{{ fleet.bugs ? "need fixing" : "all clear" }}</div>
      </div>
      <div class="kpi" :class="{ alarm: fleet.blocked }">
        <div class="kpi-label">Blocked</div>
        <div class="kpi-num" :class="fleet.blocked ? 'c-red' : 'c-sage'">{{ fleet.blocked }}</div>
        <div class="kpi-sub">{{ fleet.blocked ? "waiting on you" : "nothing stuck" }}</div>
      </div>
      <div class="kpi kpi-wide">
        <div class="kpi-label">Overall Completion</div>
        <div class="kpi-num c-sage">{{ fleet.pct }}<small>%</small></div>
        <ProgressBar :total="fleet.total" :done="fleet.done" :wip="fleet.wip" :blocked="fleet.blocked" :height="5" />
        <div class="kpi-sub">{{ fleet.done }} / {{ fleet.total }} done</div>
      </div>
    </section>

    <!-- Triage -->
    <section class="panel triage">
      <div class="panel-h">
        <div class="tabs" role="tablist">
          <button role="tab" class="tab" :class="{ on: tab === 'attention' }" @click="tab = 'attention'">
            <span class="dot red"></span>Attention Needed <span class="count">{{ attention.length }}</span>
          </button>
          <button role="tab" class="tab" :class="{ on: tab === 'wip' }" @click="tab = 'wip'">
            <span class="dot copper"></span>Active WIP <span class="count">{{ activeWip.length }}</span>
          </button>
        </div>
        <span v-if="failed.length" class="muted mono small" :title="failed.join(', ')">
          {{ failed.length }} project(s) failed to load
        </span>
      </div>

      <div v-if="loading && !all.length" class="empty">Loading items across projects…</div>

      <template v-else-if="tab === 'attention'">
        <div v-if="!attention.length" class="all-clear">
          <span class="ac-check">✓</span>
          <div><strong>All clear.</strong> <span class="muted">No open bugs or blocked items anywhere.</span></div>
        </div>
        <ul v-else class="tri-list">
          <li v-for="i in attShown" :key="i.id">
            <button class="tri-row" @click="emit('open', i.project_slug, i.id)">
              <span class="tri-state" :class="i.status === 'blocked' ? 'st-blocked' : 'st-bug'">
                {{ i.status === "blocked" ? "blocked" : "bug" }}
              </span>
              <span class="pri mono" :class="`pri-${i.priority}`">{{ i.priority.toUpperCase() }}</span>
              <span class="tri-title">
                <span class="mono muted">#{{ i.id }}</span> {{ i.title }}
              </span>
              <span class="proj-badge">{{ nameOf.get(i.project_slug) }}</span>
              <span class="mono muted when">{{ ago(i.updated_at) }}</span>
              <span class="go" aria-hidden="true">→</span>
            </button>
          </li>
        </ul>
        <button v-if="attention.length > ATT_LIMIT" class="btn btn-xs more" @click="showAllAtt = !showAllAtt">
          {{ showAllAtt ? "Show fewer" : `Show all ${attention.length}` }}
        </button>
      </template>

      <template v-else>
        <div v-if="!activeWip.length" class="empty">No item is in progress right now. Agents are idle.</div>
        <ul v-else class="tri-list">
          <li v-for="i in activeWip" :key="i.id">
            <button class="tri-row" @click="emit('open', i.project_slug, i.id)">
              <span class="tri-state st-wip"><span class="pulse"></span>wip</span>
              <span class="pri mono" :class="`pri-${i.priority}`">{{ i.priority.toUpperCase() }}</span>
              <span class="tri-title">
                <span class="mono muted">#{{ i.id }}</span> {{ i.title }}
              </span>
              <span class="proj-badge">{{ nameOf.get(i.project_slug) }}</span>
              <span class="mono agent">{{ i.agent || "—" }}</span>
              <span class="mono muted when">{{ ago(i.updated_at) }}</span>
              <span class="go" aria-hidden="true">→</span>
            </button>
          </li>
        </ul>
      </template>
    </section>

    <!-- Projects grid -->
    <section>
      <div class="grid-h">
        <span class="sec-h">Projects ({{ projects.length }})</span>
        <label class="sort muted">
          Sort
          <select v-model="sort">
            <option value="attention">Needs attention</option>
            <option value="recent">Recently updated</option>
            <option value="progress">Progress</option>
            <option value="name">Name</option>
          </select>
        </label>
      </div>

      <div v-if="!projects.length" class="panel empty-grid">
        <strong>No projects yet.</strong>
        <span class="muted">Register a repo to start steering agents.</span>
        <button class="btn btn-primary btn-xs" @click="emit('new-project')">+ New Project</button>
      </div>

      <div v-else class="grid">
        <article
          v-for="p in sorted"
          :key="p.slug"
          class="pcard"
          tabindex="0"
          role="button"
          :aria-label="`Open ${p.name || p.slug}`"
          @click="emit('open', p.slug)"
          @keydown.enter.self="emit('open', p.slug)"
        >
          <div class="pc-top">
            <h3>{{ p.name || p.slug }}</h3>
            <span class="ver mono">
              <span class="c-sage">{{ p.version || "—" }}</span>
              <template v-if="p.next_version"><span class="muted"> → </span><span class="c-blue">{{ p.next_version }}</span></template>
            </span>
          </div>
          <div class="pc-meta">
            <RepoLink :repo="p.repo" />
            <span v-if="p.host" class="host mono">@{{ p.host }}</span>
          </div>

          <div v-if="p.focus" class="pc-focus" :title="p.focus">
            <span class="pf-k">Focus</span><span class="pf-v">{{ p.focus }}</span>
          </div>

          <p class="pc-sum" :class="{ muted: !p.summary }">{{ p.summary || "No AI summary yet." }}</p>

          <div class="pc-prog">
            <ProgressBar :total="p.stats.total" :done="p.stats.done" :wip="p.stats.wip" :blocked="p.stats.blocked" />
            <span class="mono pct">{{ p.stats.pct }}%</span>
          </div>

          <div class="pc-foot mono">
            <span class="chip" :class="{ 'c-copper': p.stats.wip }">{{ p.stats.wip }} wip</span>
            <span class="chip" :class="p.stats.open_bugs ? 'c-red' : 'c-sage'">{{ p.stats.open_bugs }} bug{{ p.stats.open_bugs === 1 ? "" : "s" }}</span>
            <span v-if="p.stats.blocked" class="chip c-red">{{ p.stats.blocked }} blocked</span>
            <span class="muted grow-r">{{ p.stats.done }}/{{ p.stats.total }} · {{ ago(p.updated_at) }}</span>
          </div>
        </article>
      </div>
    </section>
  </div>
</template>

<style scoped>
.ov { display: flex; flex-direction: column; gap: 18px; max-width: 1280px; }
.ov-head { display: flex; justify-content: space-between; align-items: flex-end; gap: 12px; }
.eyebrow { font-size: 10.5px; letter-spacing: 0.14em; text-transform: uppercase; color: var(--copper); font-weight: 800; }
.ov-head h1 { font-size: 22px; letter-spacing: -0.01em; margin-top: 2px; }
.sub { font-size: 12.5px; margin-top: 3px; }
.small { font-size: 11px; }

.c-sage { color: var(--sage); }
.c-red { color: var(--red); }
.c-copper { color: var(--copper); }
.c-blue { color: var(--blue); }

/* KPIs */
.kpis { display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)) minmax(0, 1.6fr); gap: 10px; }
.kpi {
  background: var(--panel); border: 1px solid var(--line); border-radius: 12px; padding: 12px 14px;
  display: flex; flex-direction: column; gap: 4px; box-shadow: var(--shadow-sm);
}
.kpi.hot { border-color: rgba(224, 142, 69, 0.35); }
.kpi.alarm { border-color: rgba(248, 113, 113, 0.35); background: linear-gradient(180deg, rgba(248, 113, 113, 0.05), transparent 70%), var(--panel); }
.kpi-label { font-size: 10.5px; text-transform: uppercase; letter-spacing: 0.1em; color: var(--muted); font-weight: 700; }
.kpi-num { font-family: var(--mono); font-size: 26px; font-weight: 700; line-height: 1.1; font-variant-numeric: tabular-nums; }
.kpi-num small { font-size: 15px; margin-left: 1px; }
.kpi-sub { font-size: 11px; color: var(--muted); }
@media (max-width: 1280px) { .kpis { grid-template-columns: repeat(2, minmax(0, 1fr)); } .kpi-wide { grid-column: 1 / -1; } }

/* Panel */
.panel { background: var(--panel); border: 1px solid var(--line); border-radius: 12px; padding: 12px 14px; box-shadow: var(--shadow-sm); }
.panel-h { display: flex; justify-content: space-between; align-items: center; gap: 8px; margin-bottom: 8px; }
.tabs { display: flex; gap: 4px; background: var(--bg); padding: 3px; border-radius: 9px; border: 1px solid var(--line); }
.tab {
  background: transparent; border: none; color: var(--muted); font-size: 12px; font-weight: 600;
  padding: 5px 10px; border-radius: 7px; cursor: pointer; display: inline-flex; align-items: center; gap: 6px;
}
.tab:hover { color: var(--text); }
.tab.on { background: var(--card-hi); color: var(--text); box-shadow: 0 1px 0 rgba(255, 255, 255, 0.04) inset; }
.count { font-family: var(--mono); font-size: 10.5px; background: var(--card); border: 1px solid var(--line-hi); border-radius: 99px; padding: 0 6px; }
.dot { width: 7px; height: 7px; border-radius: 50%; }
.dot.red { background: var(--red); }
.dot.copper { background: var(--copper); }

.tri-list { list-style: none; display: flex; flex-direction: column; }
.tri-list li + li { border-top: 1px solid var(--line); }
.tri-row {
  width: 100%; display: flex; align-items: center; gap: 10px; text-align: left;
  background: transparent; border: none; padding: 8px 6px; border-radius: 7px; cursor: pointer; font-size: 13px;
}
.tri-row:hover { background: var(--card); }
.tri-row:hover .go { opacity: 1; transform: translateX(0); }
.tri-state {
  flex: none; width: 66px; text-align: center; font-family: var(--mono); font-size: 10px; font-weight: 700;
  text-transform: uppercase; padding: 2px 0; border-radius: 4px; display: inline-flex; align-items: center; justify-content: center; gap: 5px;
}
.st-blocked { background: var(--red); color: #1a0b0b; }
.st-bug { background: var(--red-dim); color: var(--red); }
.st-wip { background: var(--copper-dim); color: var(--copper); }
.pulse { width: 6px; height: 6px; border-radius: 50%; background: var(--copper); animation: pulse 1.6s ease-in-out infinite; }
@keyframes pulse { 50% { opacity: 0.3; } }
.pri { flex: none; font-size: 10.5px; font-weight: 700; width: 22px; }
.pri-p1 { color: var(--red); }
.pri-p2 { color: var(--copper); }
.pri-p3 { color: var(--muted); }
.tri-title { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.proj-badge {
  flex: none; max-width: 160px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap;
  font-size: 11px; font-weight: 600; padding: 1px 8px; border-radius: 99px;
  background: var(--card-hi); border: 1px solid var(--line-hi); color: #d6cfc7;
}
.agent { flex: none; font-size: 11px; color: var(--copper); max-width: 110px; overflow: hidden; text-overflow: ellipsis; }
.when { flex: none; font-size: 11px; width: 62px; text-align: right; }
.go { flex: none; color: var(--copper); opacity: 0; transform: translateX(-3px); transition: 0.12s; }
.more { margin-top: 8px; }
.all-clear { display: flex; align-items: center; gap: 10px; padding: 12px 4px; font-size: 13px; }
.ac-check {
  width: 26px; height: 26px; border-radius: 50%; display: grid; place-items: center;
  background: var(--sage-dim); color: var(--sage); font-weight: 800;
}

/* Grid */
.grid-h { display: flex; justify-content: space-between; align-items: center; margin-bottom: 10px; }
.sort { font-size: 11.5px; display: inline-flex; align-items: center; gap: 6px; }
.sort select { width: auto; padding: 3px 8px; font-size: 11.5px; }
.grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(300px, 1fr)); gap: 12px; }
.pcard {
  background: var(--panel); border: 1px solid var(--line); border-radius: 12px; padding: 14px;
  display: flex; flex-direction: column; gap: 9px; cursor: pointer; box-shadow: var(--shadow-sm);
  transition: border-color 0.12s, transform 0.12s, box-shadow 0.12s; outline: none;
}
.pcard:hover, .pcard:focus-visible { border-color: var(--line-hi); transform: translateY(-1px); box-shadow: var(--shadow-md); }
.pcard:focus-visible { border-color: var(--copper); }
.pc-top { display: flex; justify-content: space-between; align-items: baseline; gap: 8px; }
.pc-top h3 { font-size: 15px; letter-spacing: -0.005em; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.ver { font-size: 11px; white-space: nowrap; }
.pc-meta { display: flex; align-items: center; gap: 10px; min-width: 0; margin-top: -4px; }
.host { font-size: 11px; color: var(--muted); white-space: nowrap; }
.pc-focus {
  display: flex; gap: 7px; align-items: center; font-size: 12px; min-width: 0;
  background: rgba(224, 142, 69, 0.08); border: 1px solid rgba(224, 142, 69, 0.3); border-radius: 7px; padding: 4px 8px;
}
.pf-k { font-size: 9.5px; font-weight: 800; letter-spacing: 0.08em; text-transform: uppercase; color: var(--copper); flex: none; }
.pf-v { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.pc-sum {
  font-size: 12.5px; line-height: 1.5; color: #cfc8bf;
  display: -webkit-box; -webkit-line-clamp: 3; line-clamp: 3; -webkit-box-orient: vertical; overflow: hidden; min-height: 3em;
}
.pc-sum.muted { color: var(--muted); font-style: italic; }
.pc-prog { display: flex; align-items: center; gap: 9px; margin-top: auto; }
.pct { font-size: 11.5px; font-weight: 700; color: var(--sage); width: 34px; text-align: right; }
.pc-foot { display: flex; align-items: center; gap: 6px; font-size: 11px; flex-wrap: wrap; }
.chip { padding: 1px 7px; border-radius: 99px; border: 1px solid var(--line-hi); color: var(--muted); }
.chip.c-red { border-color: rgba(248, 113, 113, 0.4); background: var(--red-dim); color: var(--red); }
.chip.c-sage { border-color: rgba(74, 222, 128, 0.3); color: var(--sage); }
.chip.c-copper { border-color: rgba(224, 142, 69, 0.4); background: var(--copper-dim); color: var(--copper); }
.grow-r { margin-left: auto; }
.empty-grid { display: flex; flex-direction: column; align-items: flex-start; gap: 6px; padding: 20px; }
</style>
