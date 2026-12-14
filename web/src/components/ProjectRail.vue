<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, reactive, ref, watch } from "vue";
import { age, api, toast, toastError } from "../api";
import { repoLabel } from "../links";
import { RECENT_HOURS, type ProjectDto } from "../types";

const props = defineProps<{
  projects: ProjectDto[];
  activeSlug: string;
  overview: boolean;
  showLock: boolean;
  settings: boolean;
  loading: boolean;
}>();
const emit = defineEmits<{ select: [slug: string]; overview: []; settings: []; created: [project: ProjectDto]; lock: [] }>();

const open = ref(false);
const busy = ref(false);
const form = reactive({ slug: "", repo: "", host: "", version: "v0.1.0" });
const slugInput = ref<HTMLInputElement>();

// ---------- inbox buckets ----------
// Working: something in wip/review/blocked. Recent: nothing in flight, active in the last
// RECENT_HOURS. Settled: quiet longer than that. Recent and Settled are pinned to the bottom.
type Bucket = "recent" | "settled";
const now = ref(Date.now());
const tick = setInterval(() => (now.value = Date.now()), 60_000);
onBeforeUnmount(() => clearInterval(tick));

const since = (p: ProjectDto) => now.value - Date.parse(p.last_activity);
const byActivity = (a: ProjectDto, b: ProjectDto) => since(a) - since(b);
const buckets = computed(() => {
  const working: ProjectDto[] = [];
  const recent: ProjectDto[] = [];
  const settled: ProjectDto[] = [];
  for (const p of props.projects) {
    if (p.stats.wip + p.stats.blocked > 0) working.push(p);
    else if (since(p) < RECENT_HOURS * 3600e3) recent.push(p);
    else settled.push(p);
  }
  // Stuck projects first: they need a human soonest.
  working.sort((a, b) => Number(b.stats.blocked > 0) - Number(a.stats.blocked > 0) || byActivity(a, b));
  recent.sort(byActivity);
  settled.sort(byActivity);
  return { working, recent, settled };
});

const STORE_KEY = "trk.rail.open";
const openSec = reactive<Record<Bucket, boolean>>({ recent: true, settled: false });
try {
  Object.assign(openSec, JSON.parse(localStorage.getItem(STORE_KEY) ?? "{}"));
} catch {
  /* storage blocked or bad JSON: keep defaults */
}
watch(openSec, (v) => {
  try {
    localStorage.setItem(STORE_KEY, JSON.stringify(v));
  } catch {
    /* preference just won't persist */
  }
});
// Opening a settled project from elsewhere (overview, deep link) should show where it lives.
watch(
  () => props.activeSlug,
  (slug) => {
    if (props.overview) return;
    if (buckets.value.recent.some((p) => p.slug === slug)) openSec.recent = true;
    if (buckets.value.settled.some((p) => p.slug === slug)) openSec.settled = true;
  },
);

// ---------- progress strip ----------
// One segment per status, sized by count, so unstarted work shows next to what's done.
// Done splits into released and merged-on-main, so work waiting for a release stands out.
const SEGMENTS = [
  ["done", "released"],
  ["main", "merged, not released"],
  ["wip", "in progress"],
  ["review", "in review"],
  ["blocked", "blocked"],
  ["todo", "not started"],
] as const;
function strip(p: ProjectDto) {
  const s = p.stats;
  const n = { done: s.done - s.unreleased, main: s.unreleased, wip: s.wip - s.review, review: s.review, blocked: s.blocked, todo: s.total - s.done - s.wip - s.blocked };
  const segs = SEGMENTS.filter(([k]) => n[k] > 0).map(([k, label]) => ({ k, n: n[k], label }));
  return { segs, title: segs.map((g) => `${g.n} ${g.label}`).join(" · ") };
}

const unrelTitle = (p: ProjectDto) =>
  `${p.stats.unreleased} merged, not in a release yet${p.version ? ` (latest ${p.version})` : ""}`;

const attentionTotal = computed(() =>
  props.projects.reduce((n, p) => n + p.stats.open_bugs + p.stats.blocked, 0),
);

async function openForm() {
  open.value = true;
  await nextTick();
  slugInput.value?.focus();
}
defineExpose({ openForm });

async function create() {
  const slug = form.slug.trim().toLowerCase().replace(/[^a-z0-9_-]+/g, "-").replace(/^-+|-+$/g, "");
  if (!slug) return toast("Enter a project slug", true);
  busy.value = true;
  try {
    const p = await api.createProject({
      slug,
      repo: form.repo.trim() || undefined,
      host: form.host.trim() || undefined,
      version: form.version.trim() || undefined,
    });
    Object.assign(form, { slug: "", repo: "", host: "" });
    open.value = false;
    emit("created", p);
    toast(`Created project ${p.slug}`);
  } catch (e) {
    toastError(e);
  } finally {
    busy.value = false;
  }
}
</script>

<template>
  <aside class="col left">
    <div class="brand">
      <img src="/logo.svg" alt="" width="24" height="24" />
      <span>trk</span>
    </div>

    <button class="nav" :class="{ on: overview }" title="Overview (g o)" @click="emit('overview')">
      <span>Overview</span>
      <span
        v-if="attentionTotal"
        class="att mono"
        :title="`${attentionTotal} open bugs + blocked items across all projects`"
      >{{ attentionTotal }}</span>
    </button>

    <div class="lbl"><span>Working</span><span class="mono">{{ buckets.working.length || "" }}</span></div>

    <nav class="list" aria-label="Projects with work in flight">
      <div v-if="loading && !projects.length" class="quiet pad">Loading projects…</div>
      <div v-else-if="!projects.length" class="quiet pad">No projects yet. Register your first repo below.</div>
      <div v-else-if="!buckets.working.length" class="quiet pad">Nothing in flight.</div>

      <button
        v-for="p in buckets.working"
        :key="p.slug"
        class="proj"
        :class="{ on: !overview && p.slug === activeSlug }"
        :title="p.repo ? repoLabel(p.repo) : p.slug"
        @click="emit('select', p.slug)"
      >
        <span class="nm">{{ p.name || p.slug }}</span>
        <span class="end">
          <span v-if="p.stats.unreleased" class="unrel mono" :title="unrelTitle(p)">
            <svg viewBox="0 0 12 12" aria-hidden="true"><path d="M6 1 10.5 3.4v5.2L6 11 1.5 8.6V3.4z" /><path d="M1.5 3.4 6 5.8l4.5-2.4M6 5.8V11" /></svg>{{ p.stats.unreleased }}
          </span>
          <span class="age mono" :title="p.last_activity">{{ now && age(p.last_activity) }}</span>
        </span>
        <span class="meta mono">
          <span v-if="p.stats.blocked" class="pill c-red" :title="`${p.stats.blocked} blocked`"><span class="dot blocked"></span>{{ p.stats.blocked }}</span>
          <span v-if="p.stats.wip - p.stats.review" class="pill c-copper" :title="`${p.stats.wip - p.stats.review} in progress`"><span class="dot wip"></span>{{ p.stats.wip - p.stats.review }}</span>
          <span v-if="p.stats.review" class="pill c-teal" :title="`${p.stats.review} in review`"><span class="dot review"></span>{{ p.stats.review }}</span>
          <span class="what">{{ p.last_item }}</span>
        </span>
        <span v-if="p.stats.total" class="strip" :title="strip(p).title" aria-hidden="true">
          <i v-for="g in strip(p).segs" :key="g.k" :class="g.k" :style="{ flexGrow: g.n }"></i>
        </span>
      </button>

      <form v-if="open" class="new-form stack" @submit.prevent="create">
        <div class="nf-h">New project</div>
        <input ref="slugInput" v-model="form.slug" type="text" placeholder="Slug, e.g. billing-api" aria-label="Project slug" />
        <input v-model="form.repo" type="text" placeholder="Git remote, e.g. github.com/ops/billing-api" aria-label="Git remote" />
        <div class="form-grid-2">
          <input v-model="form.host" type="text" placeholder="Host" aria-label="Host" />
          <input v-model="form.version" type="text" placeholder="v0.1.0" aria-label="Version" />
        </div>
        <div class="row">
          <button class="btn btn-primary btn-xs grow" :disabled="busy">{{ busy ? "Creating…" : "Create" }}</button>
          <button type="button" class="btn btn-xs" @click="open = false">Cancel</button>
        </div>
      </form>
      <button v-else class="new" @click="openForm">+ New project</button>
    </nav>

    <div class="pinned">
      <section v-for="b in (['recent', 'settled'] as const)" :key="b" class="sec" :class="{ closed: !openSec[b] }">
        <button class="sec-h" :aria-expanded="openSec[b]" @click="openSec[b] = !openSec[b]">
          <span>{{ b === "recent" ? "Recent" : "Settled" }}</span>
          <span class="n mono">{{ buckets[b].length }}</span>
          <svg class="chev" width="10" height="10" viewBox="0 0 10 10" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true">
            <path d="M2 3.5 5 6.5 8 3.5" />
          </svg>
        </button>
        <div v-if="openSec[b]" class="rows">
          <div v-if="!buckets[b].length" class="quiet pad">
            {{ b === "recent" ? `Nothing closed in the last ${RECENT_HOURS / 24} days.` : "Nothing settled." }}
          </div>
          <button
            v-for="p in buckets[b]"
            :key="p.slug"
            class="proj"
            :class="[b, { on: !overview && p.slug === activeSlug }]"
            :title="p.repo ? repoLabel(p.repo) : p.slug"
            @click="emit('select', p.slug)"
          >
            <span class="nm">{{ p.name || p.slug }}</span>
            <span class="end">
          <span v-if="p.stats.unreleased" class="unrel mono" :title="unrelTitle(p)">
            <svg viewBox="0 0 12 12" aria-hidden="true"><path d="M6 1 10.5 3.4v5.2L6 11 1.5 8.6V3.4z" /><path d="M1.5 3.4 6 5.8l4.5-2.4M6 5.8V11" /></svg>{{ p.stats.unreleased }}
          </span>
          <span class="age mono" :title="p.last_activity">{{ now && age(p.last_activity) }}</span>
        </span>
            <span class="meta mono">
              <span v-if="b === 'recent' && p.stats.done_recent" class="pill c-sage" :title="`${p.stats.done_recent} done recently`"><span class="dot done"></span>{{ p.stats.done_recent }}</span>
              <span class="what">{{ p.last_item || "No items yet" }}</span>
            </span>
            <span v-if="p.stats.total" class="strip" :title="strip(p).title" aria-hidden="true">
              <i v-for="g in strip(p).segs" :key="g.k" :class="g.k" :style="{ flexGrow: g.n }"></i>
            </span>
          </button>
        </div>
      </section>
    </div>

    <div class="rail-foot">
      <button class="logout" :class="{ on: settings }" title="Settings (g s)" @click="emit('settings')">
        <svg width="15" height="15" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
          <path d="M2.5 4.5h6M11.5 4.5h2M2.5 11.5h2M7.5 11.5h6" />
          <circle cx="10" cy="4.5" r="1.5" />
          <circle cx="6" cy="11.5" r="1.5" />
        </svg>
        <span>Settings</span>
      </button>
      <button v-if="showLock" class="logout" title="Sign out of the dashboard" @click="emit('lock')">
        <svg width="15" height="15" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
          <path d="M6 2.5H3.5a1 1 0 0 0-1 1v9a1 1 0 0 0 1 1H6" />
          <path d="M10.5 11 13.5 8l-3-3M13.5 8H6" />
        </svg>
        <span>Log out</span>
      </button>
    </div>
  </aside>
</template>

<style scoped>
.brand { display: flex; align-items: center; gap: 9px; padding: 0 8px 16px; font: 700 18px var(--display); letter-spacing: -0.02em; }
.brand img { display: block; border-radius: 6px; }

.nav, .proj {
  display: grid; grid-template-columns: minmax(0, 1fr) auto; gap: 6px 8px; align-items: center;
  width: 100%; padding: 9px 10px; border: none; border-radius: 10px; background: transparent;
  text-align: left; color: var(--muted); cursor: pointer; transition: background 0.12s, color 0.12s;
}
.nav { font-weight: 500; }
.nav:hover, .proj:hover { background: var(--bg); color: var(--text); }
.nav.on, .proj.on { background: var(--card); color: var(--text); }
.att { font-size: 11.5px; font-weight: 600; color: var(--red); }

.lbl { display: flex; justify-content: space-between; font-size: 12.5px; color: var(--faint); padding: 18px 10px 6px; }
.lbl .mono { font-size: 11.5px; }
/* Working scrolls; Recent/Settled stay pinned under it. */
.list { flex: 1 1 auto; min-height: 80px; overflow-y: auto; display: flex; flex-direction: column; gap: 2px; }
.pad { padding: 8px 10px; }
.proj { gap: 3px 8px; }
.nm { font-weight: 500; font-size: 14px; color: var(--text); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.age { font-size: 11.5px; color: var(--faint); }
.end { display: flex; align-items: center; gap: 7px; }
/* Merged to main, waiting on a release. */
.unrel { display: inline-flex; align-items: center; gap: 3px; font-size: 11px; font-weight: 600; color: var(--unreleased); }
.unrel svg { width: 12px; height: 12px; fill: none; stroke: currentColor; stroke-width: 1.25; stroke-linejoin: round; }
.meta { grid-column: 1 / -1; display: flex; align-items: center; gap: 8px; min-width: 0; font-size: 11.5px; color: var(--faint); }
.what { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font: 12px var(--sans); }
.pill { display: inline-flex; align-items: center; gap: 4px; }
.pill .dot { width: 7px; height: 7px; }
.proj.settled .nm { color: var(--muted); }

/* Progress strip: status hues, todo drawn as an outline so it reads as "left to do". */
.strip { grid-column: 1 / -1; display: flex; gap: 2px; height: 4px; margin-top: 3px; }
.strip i { flex: 1 1 0; min-width: 3px; border-radius: 2px; }
.strip .done { background: var(--st-done); opacity: 0.55; }
.strip .main { background: repeating-linear-gradient(135deg, var(--st-done) 0 2px, transparent 2px 4px); box-shadow: inset 0 0 0 1px var(--st-done); }
.strip .wip { background: var(--st-wip); }
.strip .review { background: var(--st-review); }
.strip .blocked { background: var(--st-blocked); }
.strip .todo { box-shadow: inset 0 0 0 1px var(--st-todo); }
.proj.settled .strip { opacity: 0.6; }

.pinned { flex: none; max-height: 48%; overflow-y: auto; margin-top: 8px; padding-top: 6px; border-top: 1px solid var(--line); }
.sec-h {
  display: flex; align-items: center; gap: 6px; width: 100%; padding: 7px 10px; border: none; border-radius: 8px;
  background: none; color: var(--faint); font-size: 12.5px; cursor: pointer; text-align: left;
}
.sec-h:hover { color: var(--muted); }
.sec-h .n { margin-left: auto; font-size: 11.5px; }
.chev { flex: none; transition: transform 0.15s; }
.sec.closed .chev { transform: rotate(-90deg); }
.rows { display: flex; flex-direction: column; gap: 2px; padding-bottom: 4px; }

.new { background: none; border: none; text-align: left; color: var(--faint); padding: 10px; font-size: 13px; cursor: pointer; border-radius: 10px; }
.new:hover { color: var(--text); }
.new-form { margin-top: 8px; padding: 12px 10px; border-top: 1px solid var(--line); }
.nf-h { font: 600 15px var(--display); }

.rail-foot { margin-top: 6px; padding-top: 6px; border-top: 1px solid var(--line); }
.logout {
  display: flex; align-items: center; gap: 9px; width: 100%; padding: 9px 10px; border: none; border-radius: 10px;
  background: transparent; color: var(--muted); font-size: 13.5px; cursor: pointer; text-align: left;
  transition: background 0.12s, color 0.12s;
}
.logout:hover { background: var(--bg); color: var(--text); }
.logout.on { background: var(--card); color: var(--text); }
.logout svg { flex: none; }
</style>
