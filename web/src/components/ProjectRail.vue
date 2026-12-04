<script setup lang="ts">
import { computed, nextTick, reactive, ref } from "vue";
import { api, toast, toastError } from "../api";
import { repoLabel } from "../links";
import type { ProjectDto } from "../types";
import ProgressBar from "./ProgressBar.vue";

const props = defineProps<{
  projects: ProjectDto[];
  activeSlug: string;
  overview: boolean;
  showLock: boolean;
  loading: boolean;
}>();
const emit = defineEmits<{ select: [slug: string]; overview: []; created: [project: ProjectDto]; lock: [] }>();

const open = ref(false);
const busy = ref(false);
const form = reactive({ slug: "", repo: "", host: "", version: "v0.1.0" });
const slugInput = ref<HTMLInputElement>();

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
      <span class="logo mono">trk</span>
      <span class="brand-name">Steering Studio</span>
    </div>

    <button class="ov-entry" :class="{ active: overview }" @click="emit('overview')">
      <svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true">
        <rect x="1.5" y="1.5" width="5.5" height="5.5" rx="1.2" fill="none" stroke="currentColor" stroke-width="1.4" />
        <rect x="9" y="1.5" width="5.5" height="5.5" rx="1.2" fill="none" stroke="currentColor" stroke-width="1.4" />
        <rect x="1.5" y="9" width="5.5" height="5.5" rx="1.2" fill="none" stroke="currentColor" stroke-width="1.4" />
        <rect x="9" y="9" width="5.5" height="5.5" rx="1.2" fill="none" stroke="currentColor" stroke-width="1.4" />
      </svg>
      <span class="grow">Overview</span>
      <span v-if="attentionTotal" class="att mono" :title="`${attentionTotal} open bugs + blocked items across all projects`">
        {{ attentionTotal }}
      </span>
      <kbd class="mono">g o</kbd>
    </button>

    <div class="sec-row">
      <span class="sec-h">Projects <span class="mono cnt">{{ projects.length }}</span></span>
      <button class="btn btn-xs" :class="open ? '' : 'btn-primary'" @click="open ? (open = false) : openForm()">
        {{ open ? "Close" : "+ Project" }}
      </button>
    </div>

    <form v-if="open" class="proj-form stack" @submit.prevent="create">
      <div class="pf-title">New Project</div>
      <input ref="slugInput" v-model="form.slug" type="text" placeholder="Project slug (e.g. billing-api)" />
      <input v-model="form.repo" type="text" placeholder="Git remote (e.g. github.com/ops/billing-api)" />
      <div class="form-grid-2">
        <input v-model="form.host" type="text" placeholder="Host (falcon)" />
        <input v-model="form.version" type="text" placeholder="v0.1.0" />
      </div>
      <div class="row">
        <button class="btn btn-primary btn-xs grow" :disabled="busy">{{ busy ? "Creating…" : "Create" }}</button>
        <button type="button" class="btn btn-xs" @click="open = false">Cancel</button>
      </div>
    </form>

    <nav class="grow list">
      <div v-if="loading && !projects.length" class="empty">Loading projects…</div>
      <div v-else-if="!projects.length" class="rail-empty">
        <strong>No projects yet.</strong>
        <span class="muted">Hit <b>+ Project</b> to register your first repo.</span>
      </div>
      <button
        v-for="p in projects"
        :key="p.slug"
        class="p-card"
        :class="{ active: !overview && p.slug === activeSlug }"
        :title="p.repo ? repoLabel(p.repo) : p.slug"
        @click="emit('select', p.slug)"
      >
        <div class="p-top">
          <strong class="p-name">{{ p.name || p.slug }}</strong>
          <span class="ver mono">{{ p.version }}</span>
        </div>
        <div v-if="p.focus" class="p-focus-tag" :title="p.focus">◆ {{ p.focus }}</div>
        <ProgressBar :total="p.stats.total" :done="p.stats.done" :wip="p.stats.wip" :blocked="p.stats.blocked" :height="4" />
        <div class="p-foot mono">
          <span :class="p.stats.open_bugs ? 'c-red' : ''">{{ p.stats.open_bugs }} bug{{ p.stats.open_bugs === 1 ? "" : "s" }}</span>
          <span :class="p.stats.wip ? 'c-copper' : ''">{{ p.stats.wip }} wip</span>
          <span v-if="p.stats.blocked" class="c-red">{{ p.stats.blocked }} blk</span>
          <span class="pct">{{ p.stats.pct }}%</span>
        </div>
      </button>
    </nav>

    <div class="rail-foot">
      <span class="muted mono">Press <kbd>g o</kbd> for overview</span>
      <button v-if="showLock" class="btn btn-xs" title="Log out (clear session cookie)" @click="emit('lock')">Lock</button>
    </div>
  </aside>
</template>

<style scoped>
.brand { display: flex; align-items: center; gap: 8px; padding: 2px 2px 14px; }
.logo {
  font-weight: 800; font-size: 11.5px; letter-spacing: 0.08em; color: #141210; background: var(--copper);
  padding: 2px 6px; border-radius: 5px;
}
.brand-name { font-weight: 700; font-size: 13px; letter-spacing: -0.005em; }

.ov-entry {
  display: flex; align-items: center; gap: 9px; width: 100%; text-align: left;
  background: var(--card); border: 1px solid var(--line); border-radius: 9px; padding: 9px 10px;
  font-weight: 600; font-size: 13px; cursor: pointer; margin-bottom: 18px; color: var(--text);
  transition: border-color 0.12s, background 0.12s;
}
.ov-entry svg { color: var(--muted); flex: none; }
.ov-entry:hover { border-color: var(--line-hi); }
.ov-entry.active { border-color: var(--copper); background: var(--card-hi); box-shadow: inset 3px 0 0 var(--copper); }
.ov-entry.active svg { color: var(--copper); }
.att { font-size: 10.5px; font-weight: 700; background: var(--red); color: #1a0b0b; border-radius: 99px; padding: 0 6px; }
kbd {
  font-family: var(--mono); font-size: 9.5px; color: var(--muted); border: 1px solid var(--line-hi);
  border-bottom-width: 2px; border-radius: 4px; padding: 0 4px; background: var(--bg);
}

.cnt { color: var(--muted); font-weight: 400; margin-left: 4px; letter-spacing: 0; }
.proj-form { background: var(--card); border: 1px solid var(--copper); border-radius: 9px; padding: 10px; margin-bottom: 10px; }
.pf-title { font-size: 11.5px; font-weight: 700; color: var(--copper); }
.rail-empty { display: flex; flex-direction: column; gap: 6px; font-size: 12.5px; line-height: 1.45; padding: 14px 4px; }

.list { display: flex; flex-direction: column; gap: 6px; }
.p-card {
  display: flex; flex-direction: column; gap: 6px; width: 100%; text-align: left; color: var(--text);
  background: transparent; border: 1px solid transparent; border-radius: 9px; padding: 9px 10px;
  cursor: pointer; transition: border-color 0.12s, background 0.12s;
}
.p-card:hover { background: var(--card); border-color: var(--line); }
.p-card.active { border-color: var(--copper); box-shadow: inset 3px 0 0 var(--copper); background: var(--card-hi); }
.p-top { display: flex; justify-content: space-between; align-items: baseline; gap: 6px; min-width: 0; }
.p-name { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: 13px; }
.ver { font-size: 10.5px; color: var(--sage); flex: none; }
.p-focus-tag {
  font-size: 11px; color: var(--copper); white-space: nowrap; overflow: hidden; text-overflow: ellipsis;
}
.p-foot { display: flex; gap: 9px; font-size: 10.5px; color: var(--muted); }
.pct { margin-left: auto; color: var(--sage); }
.c-red { color: var(--red); }
.c-copper { color: var(--copper); }
.rail-foot {
  margin-top: 16px; padding-top: 12px; border-top: 1px solid var(--line);
  display: flex; justify-content: space-between; align-items: center; font-size: 10.5px;
}
</style>
