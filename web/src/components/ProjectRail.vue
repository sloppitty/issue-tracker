<script setup lang="ts">
import { computed, nextTick, reactive, ref } from "vue";
import { api, toast, toastError } from "../api";
import { repoLabel } from "../links";
import type { ProjectDto } from "../types";
import ProgressBar from "./ProgressBar.vue";
import ProjectStatus from "./ProjectStatus.vue";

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
      <img src="/logo.svg" alt="" width="24" height="24" />
      <span>trk</span>
    </div>

    <button class="nav" :class="{ on: overview }" @click="emit('overview')">
      <span>Overview</span>
      <span
        v-if="attentionTotal"
        class="att mono"
        :title="`${attentionTotal} open bugs + blocked items across all projects`"
      >{{ attentionTotal }}</span>
    </button>

    <div class="lbl">Projects</div>

    <nav class="list">
      <div v-if="loading && !projects.length" class="quiet pad">Loading projects…</div>
      <div v-else-if="!projects.length" class="quiet pad">No projects yet. Register your first repo below.</div>

      <button
        v-for="p in projects"
        :key="p.slug"
        class="proj"
        :class="{ on: !overview && p.slug === activeSlug }"
        :title="p.repo ? repoLabel(p.repo) : p.slug"
        @click="emit('select', p.slug)"
      >
        <span class="nm">{{ p.name || p.slug }}</span>
        <span class="pc mono">{{ p.stats.pct }}%</span>
        <ProgressBar :total="p.stats.total" :done="p.stats.done" :wip="p.stats.wip" :blocked="p.stats.blocked" />
        <ProjectStatus class="sub" :stats="p.stats" />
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

    <div class="rail-foot">
      <span><kbd>g</kbd> <kbd>o</kbd> overview</span>
      <button v-if="showLock" class="link-btn" title="Log out (clear session cookie)" @click="emit('lock')">Lock</button>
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

.lbl { font-size: 12.5px; color: var(--faint); padding: 18px 10px 6px; }
.list { flex: 1; display: flex; flex-direction: column; gap: 2px; }
.pad { padding: 8px 10px; }
.nm { font-weight: 500; font-size: 14px; color: var(--text); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.pc { font-size: 12px; }
.proj :deep(.pbar), .sub { grid-column: 1 / -1; }
.sub { font-size: 12px; }

.new { background: none; border: none; text-align: left; color: var(--faint); padding: 10px; font-size: 13px; cursor: pointer; border-radius: 10px; }
.new:hover { color: var(--text); }
.new-form { margin-top: 8px; padding: 12px 10px; border-top: 1px solid var(--line); }
.nf-h { font: 600 15px var(--display); }

.rail-foot {
  margin-top: 16px; padding: 12px 10px 0; border-top: 1px solid var(--line);
  display: flex; justify-content: space-between; align-items: center; font-size: 12px; color: var(--faint);
}
kbd { font: 11px var(--mono); color: var(--muted); border: 1px solid var(--line-hi); border-radius: 4px; padding: 0 4px; }
</style>
