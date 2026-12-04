<script setup lang="ts">
import { reactive, ref } from "vue";
import { api, toast, toastError } from "../api";
import type { ProjectDto } from "../types";

defineProps<{ projects: ProjectDto[]; activeSlug: string; showLock: boolean; loading: boolean }>();
const emit = defineEmits<{ select: [slug: string]; created: [project: ProjectDto]; lock: [] }>();

const open = ref(false);
const busy = ref(false);
const form = reactive({ slug: "", repo: "", host: "", version: "v0.1.0" });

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
    <div class="sec-row">
      <span class="sec-h">Projects</span>
      <button class="btn btn-xs btn-primary" @click="open = !open">{{ open ? "Close" : "+ Project" }}</button>
    </div>

    <form v-if="open" class="proj-form stack" @submit.prevent="create">
      <div class="pf-title">New Project</div>
      <input v-model="form.slug" type="text" placeholder="Project slug (e.g. billing-api)" autofocus />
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

    <div class="grow">
      <div v-if="loading && !projects.length" class="empty">Loading projects…</div>
      <div v-else-if="!projects.length" class="rail-empty">
        <strong>No projects yet.</strong>
        <span class="muted">Hit <b>+ Project</b> to register your first repo.</span>
      </div>
      <div
        v-for="p in projects"
        :key="p.slug"
        class="p-card"
        :class="{ active: p.slug === activeSlug }"
        @click="emit('select', p.slug)"
      >
        <div class="p-top">
          <strong>{{ p.name || p.slug }}</strong>
          <span class="ver">{{ p.version }}</span>
        </div>
        <div v-if="p.summary" class="p-snip">{{ p.summary }}</div>
        <div v-if="p.focus" class="p-focus-tag">Focus: {{ p.focus }}</div>
        <div class="p-foot">
          <span :style="{ color: p.stats.open_bugs ? 'var(--red)' : 'var(--sage)' }">{{ p.stats.open_bugs }} bugs</span>
          <span>{{ p.stats.wip }} wip</span>
          <span>{{ p.stats.pct }}% done</span>
        </div>
      </div>
    </div>

    <div class="rail-foot">
      <span class="muted">{{ projects.length }} project{{ projects.length === 1 ? "" : "s" }}</span>
      <button v-if="showLock" class="btn btn-xs" title="Log out (clear session cookie)" @click="emit('lock')">Lock</button>
    </div>
  </aside>
</template>

<style scoped>
.proj-form { background: var(--card); border: 1px solid var(--copper); border-radius: 9px; padding: 10px; margin-bottom: 10px; }
.pf-title { font-size: 11.5px; font-weight: 700; color: var(--copper); }
.rail-empty { display: flex; flex-direction: column; gap: 6px; font-size: 12.5px; line-height: 1.45; padding: 14px 4px; }
.rail-empty code { color: var(--copper); }
.p-card {
  background: var(--card); border: 1px solid var(--line); border-radius: 10px; padding: 11px 12px;
  margin-bottom: 9px; cursor: pointer; transition: border-color 0.12s;
}
.p-card:hover { border-color: var(--line-hi); }
.p-card.active { border-color: var(--copper); box-shadow: inset 3px 0 0 var(--copper); background: var(--card-hi); }
.p-top { display: flex; justify-content: space-between; align-items: baseline; margin-bottom: 4px; gap: 6px; }
.ver { font-family: var(--mono); font-size: 11px; color: var(--sage); }
.p-snip {
  font-size: 12px; color: var(--muted); line-height: 1.4;
  display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden;
}
.p-focus-tag {
  margin-top: 6px; font-size: 11px; color: var(--copper); background: var(--copper-dim);
  padding: 3px 7px; border-radius: 5px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis;
}
.p-foot { display: flex; gap: 10px; font-size: 11px; font-family: var(--mono); margin-top: 7px; color: var(--muted); }
.rail-foot {
  margin-top: 16px; padding-top: 12px; border-top: 1px solid var(--line);
  display: flex; justify-content: space-between; align-items: center; font-size: 11px;
}
</style>
