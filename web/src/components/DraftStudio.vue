<script setup lang="ts">
import { ref, watch } from "vue";
import { api, toast, toastError } from "../api";
import { ITEM_TYPES, PRIORITIES, type DraftProposal, type ItemDto } from "../types";

const props = defineProps<{ slug: string; projectName: string; parents: ItemDto[] }>();
const emit = defineEmits<{ changed: [] }>();

const raw = ref("");
const proposals = ref<DraftProposal[]>([]);
const aiUsed = ref<boolean | null>(null);
const warning = ref<string | null>(null);
const parsing = ref(false);
const saving = ref(false);

// Proposals belong to one project; drop them when switching.
watch(() => props.slug, () => {
  proposals.value = [];
  aiUsed.value = null;
  warning.value = null;
});

async function parse() {
  if (!raw.value.trim()) return toast("Paste some rough notes first", true);
  parsing.value = true;
  try {
    const r = await api.draft(props.slug, raw.value);
    proposals.value = r.proposals;
    aiUsed.value = r.ai_used;
    warning.value = r.warning;
    if (!r.proposals.length) toast("No proposals extracted from that text", true);
  } catch (e) {
    toastError(e);
  } finally {
    parsing.value = false;
  }
}

async function approve() {
  const slug = props.slug;
  const todo = proposals.value.filter((p) => p.title.trim());
  if (!todo.length) return;
  saving.value = true;
  let saved = 0;
  try {
    // Sequential so ids stay in the order the user reviewed them.
    for (const p of todo) {
      await api.createItem(slug, {
        item_type: p.item_type,
        status: p.status,
        priority: p.priority,
        parent_id: p.parent_id,
        title: p.title.trim(),
        body: p.body,
        agent: aiUsed.value ? "local-ai" : "human",
        model: aiUsed.value ? "local-ai" : undefined,
      });
      proposals.value.splice(proposals.value.indexOf(p), 1);
      saved++;
    }
    raw.value = "";
    aiUsed.value = null;
    warning.value = null;
    toast(`Saved ${saved} item${saved === 1 ? "" : "s"} to ${slug}`);
  } catch (e) {
    if (saved) toast(`Saved ${saved}, then failed: ${(e as Error).message}`, true);
    else toastError(e);
  } finally {
    saving.value = false;
    if (saved) emit("changed");
  }
}

function discard() {
  proposals.value = [];
  aiUsed.value = null;
  warning.value = null;
}
</script>

<template>
  <section>
    <h3 class="sec-h spread">
      Rough notes
      <span class="aside" :title="warning ?? ''">
        {{ aiUsed === false ? "fallback parser" : aiUsed ? "local model ✓" : "local model" }}
      </span>
    </h3>
    <p class="hint">Paste anything. It gets split into items you can edit before saving.</p>
    <textarea
      v-model="raw"
      aria-label="Rough notes"
      :placeholder="'retry stalls on 503\nadd a metrics endpoint\nidea: nightly backup check'"
      @keydown.ctrl.enter="parse"
      @keydown.meta.enter="parse"
    ></textarea>
    <button class="btn btn-primary split" :disabled="parsing" @click="parse">
      {{ parsing ? "Splitting…" : "Split into items" }}
    </button>
    <div v-if="warning" class="warn">{{ warning }}</div>

    <template v-if="proposals.length">
      <div class="prop-h">{{ proposals.length }} proposed for {{ projectName }}</div>
      <div v-for="(p, idx) in proposals" :key="idx" class="prop" :class="`type-${p.item_type}`">
        <input v-model="p.title" type="text" placeholder="Title" aria-label="Title" />
        <div v-if="p.body" class="prop-body">{{ p.body }}</div>
        <div class="row prop-row">
          <select v-model="p.item_type" aria-label="Type">
            <option v-for="t in ITEM_TYPES" :key="t" :value="t">{{ t }}</option>
          </select>
          <select v-model="p.priority" aria-label="Priority">
            <option v-for="pr in PRIORITIES" :key="pr" :value="pr">{{ pr.toUpperCase() }}</option>
          </select>
          <select v-model="p.parent_id" class="grow" aria-label="Parent">
            <option :value="null">No parent</option>
            <option v-for="c in parents" :key="c.id" :value="c.id">#{{ c.id }} {{ c.title.slice(0, 24) }}</option>
          </select>
          <button class="link-btn danger" title="Drop this proposal" @click="proposals.splice(idx, 1)">Drop</button>
        </div>
      </div>
      <div class="row prop-actions">
        <button class="btn btn-primary grow" :disabled="saving" @click="approve">
          {{ saving ? "Saving…" : `Add all ${proposals.length}` }}
        </button>
        <button class="btn" :disabled="saving" @click="discard">Discard</button>
      </div>
    </template>
  </section>
</template>

<style scoped>
.hint { color: var(--muted); font-size: 13px; margin: 4px 0 10px; }
textarea { display: block; border-radius: 12px; padding: 12px; }
.split { margin-top: 10px; }
.warn { margin-top: 8px; font-size: 12.5px; color: var(--muted); }
.prop-h { margin-top: 20px; font-size: 13px; font-weight: 600; }
.prop { background: var(--panel); border: 1px solid var(--line); border-radius: 12px; padding: 10px; margin-top: 8px; --field: var(--bg); box-shadow: inset 2px 0 0 color-mix(in srgb, var(--tc) 70%, transparent); }
.prop-body { font-size: 12.5px; color: var(--muted); margin-top: 6px; white-space: pre-wrap; }
.prop-row { margin-top: 8px; }
.prop-row select { width: auto; padding: 4px 6px; font-size: 12px; }
.prop-row select.grow { min-width: 0; }
.prop-actions { margin-top: 10px; }
</style>
