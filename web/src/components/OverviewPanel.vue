<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { age, api, toastError } from "../api";
import { isClosed, workerLabel, type ItemDto, type Priority, type ProjectDto } from "../types";
import ProgressBar from "./ProgressBar.vue";
import ProjectStatus from "./ProjectStatus.vue";
import RepoLink from "./RepoLink.vue";
import TypeIcon from "./TypeIcon.vue";

const props = defineProps<{ projects: ProjectDto[]; stamp: number }>();
const emit = defineEmits<{ open: [slug: string, itemId?: number]; "new-project": [] }>();

// ---------- cross-project items ----------
const itemsBySlug = ref<Record<string, ItemDto[]>>({});
const loading = ref(false);
const loaded = ref(false);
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
  loaded.value = bad.length < slugs.length;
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

// ---------- fleet totals (from project stats; always available) ----------
const fleet = computed(() => {
  const t = { total: 0, done: 0, wip: 0, blocked: 0, bugs: 0 };
  for (const p of props.projects) {
    t.total += p.stats.total;
    t.done += p.stats.done;
    t.wip += p.stats.wip;
    t.blocked += p.stats.blocked;
    t.bugs += p.stats.open_bugs;
  }
  return t;
});

// ---------- triage ----------
const PRI_RANK: Record<Priority, number> = { p1: 0, p2: 1, p3: 2 };
const byPriThenRecent = (a: ItemDto, b: ItemDto) =>
  PRI_RANK[a.priority] - PRI_RANK[b.priority] || Date.parse(b.updated_at) - Date.parse(a.updated_at);

const attention = computed(() =>
  all.value
    .filter((i) => i.item_type !== "goal" && (i.status === "blocked" || (i.item_type === "bug" && !isClosed(i.status))))
    .sort((a, b) => Number(b.status === "blocked") - Number(a.status === "blocked") || byPriThenRecent(a, b)),
);
const activeWip = computed(() =>
  all.value
    .filter((i) => i.item_type !== "goal" && (i.status === "wip" || i.status === "review"))
    .sort((a, b) => Date.parse(b.updated_at) - Date.parse(a.updated_at)),
);

const ATT_LIMIT = 12;
const showAllAtt = ref(false);
const attShown = computed(() => (showAllAtt.value ? attention.value : attention.value.slice(0, ATT_LIMIT)));

// ---------- the opening line ----------
const today = new Date().toLocaleDateString("en-GB", { weekday: "long", day: "numeric", month: "long" });
const n = (count: number, word: string) => `${count} ${word}${count === 1 ? "" : "s"}`;
// Until items arrive, project stats give a close-enough count (a blocked bug counts twice there).
const needs = computed(() => (loaded.value ? attention.value.length : fleet.value.bugs + fleet.value.blocked));
const headline = computed(() => {
  if (!props.projects.length) return "No projects yet.";
  if (!needs.value) return "Nothing needs you.";
  return needs.value === 1 ? "1 thing needs you." : `${needs.value} things need you.`;
});
const lede = computed(() => {
  if (!props.projects.length) return "Register a repo and agents can start reporting here.";
  const f = fleet.value;
  return `${n(props.projects.length, "project")}, ${n(f.wip, "item")} in flight, ${f.done} of ${f.total} done.`;
});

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
    <header>
      <div class="date">
        <span>{{ today }}</span>
        <button class="link-btn" :disabled="loading" @click="load">{{ loading ? "Refreshing…" : "Refresh" }}</button>
      </div>
      <h1>{{ headline }}</h1>
      <p class="lede">{{ lede }}</p>
      <ProgressBar
        v-if="fleet.total"
        :total="fleet.total"
        :done="fleet.done"
        :wip="fleet.wip"
        :blocked="fleet.blocked"
        :height="6"
      />
    </header>

    <div v-if="projects.length" class="two">
      <section>
        <h2 class="sec-h">Needs you <span class="n">{{ attention.length }}</span></h2>
        <div v-if="loading && !all.length" class="quiet">Loading items across projects…</div>
        <div v-else-if="!attention.length" class="quiet">Nothing is blocked and no bugs are open.</div>
        <template v-else>
          <ul class="group">
            <li v-for="i in attShown" :key="i.id">
              <button class="tri" @click="emit('open', i.project_slug, i.id)">
                <span class="dot" :class="i.status === 'blocked' ? 'blocked' : 'bug'"></span>
                <span class="tile" :class="`type-${i.item_type}`" :title="i.item_type"><TypeIcon :type="i.item_type" /></span>
                <span class="tm">
                  <span class="tt">{{ i.title }}</span>
                  <span class="ts mono">
                    {{ nameOf.get(i.project_slug) }} · #{{ i.id }}<template v-if="i.status === 'blocked'"> · blocked</template>
                  </span>
                </span>
                <span class="tr mono">
                  <span :title="i.updated_at">{{ age(i.updated_at) }}</span>
                  <span :class="`pri-${i.priority}`">{{ i.priority.toUpperCase() }}</span>
                </span>
              </button>
            </li>
          </ul>
          <button v-if="attention.length > ATT_LIMIT" class="link-btn more" @click="showAllAtt = !showAllAtt">
            {{ showAllAtt ? "Show fewer" : `Show all ${attention.length}` }}
          </button>
        </template>
      </section>

      <section>
        <h2 class="sec-h">In flight <span class="n">{{ activeWip.length }}</span></h2>
        <div v-if="loading && !all.length" class="quiet">Loading items across projects…</div>
        <div v-else-if="!activeWip.length" class="quiet">Nothing in flight. Agents are idle.</div>
        <ul v-else class="group">
          <li v-for="i in activeWip" :key="i.id">
            <button class="tri" @click="emit('open', i.project_slug, i.id)">
              <span class="dot" :class="i.status"></span>
              <span class="tile" :class="`type-${i.item_type}`" :title="i.item_type"><TypeIcon :type="i.item_type" /></span>
              <span class="tm">
                <span class="tt">{{ i.title }}</span>
                <span class="ts mono">{{ nameOf.get(i.project_slug) }} · #{{ i.id }}{{ i.status === "review" ? " · in review" : "" }}</span>
              </span>
              <span class="tr mono">
                <span
                  v-if="workerLabel(i.machine, i.model, i.agent)"
                  class="ag"
                  :class="{ 'c-copper': i.status === 'wip' }"
                  :title="workerLabel(i.machine, i.model, i.agent)"
                >{{ workerLabel(i.machine, i.model, i.agent) }}</span>
                <span :title="i.updated_at">{{ age(i.updated_at) }}</span>
                <span :class="`pri-${i.priority}`">{{ i.priority.toUpperCase() }}</span>
              </span>
            </button>
          </li>
        </ul>
      </section>
    </div>
    <p v-if="failed.length" class="quiet" :title="failed.join(', ')">
      {{ n(failed.length, "project") }} failed to load, so these lists may be incomplete.
    </p>

    <section>
      <div class="grid-h">
        <h2 class="sec-h">Projects <span class="n">{{ projects.length }}</span></h2>
        <label v-if="projects.length > 1" class="sort">
          Sort
          <select v-model="sort">
            <option value="attention">Needs attention</option>
            <option value="recent">Recently updated</option>
            <option value="progress">Progress</option>
            <option value="name">Name</option>
          </select>
        </label>
      </div>

      <div v-if="!projects.length" class="empty-grid">
        <button class="btn btn-primary" @click="emit('new-project')">New project</button>
      </div>

      <div v-else class="cards">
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
          <div class="top">
            <h3>{{ p.name || p.slug }}</h3>
            <span class="v mono">{{ p.version || "—" }}</span>
          </div>
          <div class="where mono">
            <RepoLink :repo="p.repo" />
            <span v-if="p.host">{{ p.host }}</span>
          </div>
          <div v-if="p.focus" class="fo" :title="p.focus">{{ p.focus }}</div>
          <p class="sm" :class="{ none: !p.summary }">{{ p.summary || "No summary yet." }}</p>
          <ProgressBar :total="p.stats.total" :done="p.stats.done" :wip="p.stats.wip" :blocked="p.stats.blocked" />
          <div class="ft">
            <ProjectStatus :stats="p.stats" />
            <span class="mono" :title="p.updated_at">{{ p.stats.done }}/{{ p.stats.total }} · {{ age(p.updated_at) }}</span>
          </div>
        </article>
      </div>
    </section>
  </div>
</template>

<style scoped>
.ov { max-width: 1280px; }
.date { display: flex; justify-content: space-between; align-items: baseline; gap: 12px; font-size: 13px; color: var(--faint); }
h1 { font: 700 44px/1.05 var(--display); letter-spacing: -0.03em; margin: 10px 0 8px; }
.lede { color: var(--muted); font-size: 15px; margin-bottom: 16px; }

.two { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 0 20px; }
@media (max-width: 900px) { .two { grid-template-columns: minmax(0, 1fr); } h1 { font-size: 34px; } }
.sec-h { margin: 24px 0 8px; }

.tri {
  display: grid; grid-template-columns: 8px 22px minmax(0, 1fr) auto; gap: 0 10px; align-items: start;
  width: 100%; padding: 12px 16px; background: transparent; border: none; text-align: left; cursor: pointer;
  transition: background 0.12s;
}
.tri:hover { background: var(--card); }
.tri:focus-visible { outline-offset: -2px; border-radius: 12px; }
li + li { border-top: 1px solid var(--line); }
.tri > .dot { margin-top: 7px; }
.tm { display: flex; flex-direction: column; gap: 2px; min-width: 0; }
.tt { font-weight: 500; font-size: 14.5px; line-height: 1.4; }
.ts { font-size: 12px; color: var(--faint); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
/* Type as an icon tile, so the meta line stays short. */
.tile {
  display: inline-flex; align-items: center; justify-content: center; width: 22px; height: 22px; margin-top: 1px;
  border-radius: 6px; color: var(--tc); background: color-mix(in srgb, var(--tc) 14%, transparent);
}
.tr { display: flex; gap: 10px; font-size: 12px; color: var(--faint); white-space: nowrap; padding-top: 3px; }
.tr .ag { max-width: 190px; overflow: hidden; text-overflow: ellipsis; }
.pri-p1 { color: var(--red); font-weight: 600; }
.more { margin-top: 8px; }

.grid-h { display: flex; justify-content: space-between; align-items: baseline; gap: 12px; }
.sort { font-size: 13px; color: var(--faint); display: inline-flex; align-items: center; gap: 8px; }
.sort select { width: auto; padding: 4px 8px; }
.empty-grid { padding: 4px 0; }

.cards { display: grid; grid-template-columns: repeat(auto-fill, minmax(280px, 1fr)); gap: 14px; }
.pcard {
  background: var(--panel); border: 1px solid var(--line); border-radius: 14px; padding: 16px;
  display: flex; flex-direction: column; gap: 9px; cursor: pointer; transition: border-color 0.12s, background 0.12s;
}
.pcard:hover { border-color: var(--line-hi); background: #1e1b17; }
.top { display: flex; justify-content: space-between; align-items: baseline; gap: 8px; }
h3 { font: 600 17px/1.25 var(--display); letter-spacing: -0.015em; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.v { font-size: 12px; color: var(--faint); white-space: nowrap; }
.where { display: flex; gap: 10px; min-width: 0; font-size: 12px; color: var(--faint); margin-top: -4px; white-space: nowrap; }
.fo { color: var(--copper); font-size: 13px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.sm {
  flex: 1; color: var(--muted); font-size: 13px; line-height: 1.5;
  display: -webkit-box; -webkit-line-clamp: 4; line-clamp: 4; -webkit-box-orient: vertical; overflow: hidden;
}
.sm.none { color: var(--faint); }
.ft { display: flex; justify-content: space-between; align-items: baseline; gap: 8px; font-size: 12.5px; color: var(--muted); }
.ft .mono { font-size: 12px; color: var(--faint); white-space: nowrap; }
</style>
