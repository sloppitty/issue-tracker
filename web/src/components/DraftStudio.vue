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
  <div class="box">
    <div class="sec-row tight">
      <span class="sec-h copper">Local AI Draft Box</span>
      <span v-if="aiUsed === true" class="badge ok">Local AI</span>
      <span v-else-if="aiUsed === false" class="badge warn" :title="warning ?? ''">Heuristic fallback</span>
      <span v-else class="mono muted hint">OpenAI-compat · 0 paid tok</span>
    </div>
    <div class="muted intro">
      Dump rough thoughts, bug reports, or multi-line notes. The local model splits them into editable proposals before
      saving.
    </div>
    <textarea
      v-model="raw"
      :placeholder="'Example:\nFix bug where retry stalls on 503\nAdd prometheus metrics endpoint\nIdea: nightly postgres backup check'"
      @keydown.ctrl.enter="parse"
      @keydown.meta.enter="parse"
    ></textarea>
    <button class="btn btn-primary btn-block parse" :disabled="parsing" @click="parse">
      {{ parsing ? "Parsing…" : "Parse with Local AI" }}
    </button>
    <div v-if="warning" class="warn-line">{{ warning }}</div>

    <template v-if="proposals.length">
      <div class="prop-h">Proposed for {{ projectName }} ({{ proposals.length }}): tweak or drop before saving</div>
      <div v-for="(p, idx) in proposals" :key="idx" class="prop-item">
        <div class="row prop-row">
          <select v-model="p.item_type">
            <option v-for="t in ITEM_TYPES" :key="t" :value="t">{{ t }}</option>
          </select>
          <select v-model="p.priority">
            <option v-for="pr in PRIORITIES" :key="pr" :value="pr">{{ pr }}</option>
          </select>
          <select v-model="p.parent_id" class="grow">
            <option :value="null">No parent</option>
            <option v-for="c in parents" :key="c.id" :value="c.id">#{{ c.id }} {{ c.title.slice(0, 24) }}</option>
          </select>
          <button class="btn btn-xs btn-danger" title="Drop proposal" @click="proposals.splice(idx, 1)">×</button>
        </div>
        <input v-model="p.title" type="text" placeholder="Title" />
        <div v-if="p.body" class="prop-body muted">{{ p.body }}</div>
      </div>
      <div class="row prop-actions">
        <button class="btn btn-sage grow" :disabled="saving" @click="approve">
          {{ saving ? "Saving…" : `Approve & Add All (${proposals.length})` }}
        </button>
        <button class="btn" :disabled="saving" @click="discard">Discard</button>
      </div>
    </template>
  </div>
</template>

<style scoped>
.tight { margin-bottom: 6px; }
.copper { color: var(--copper); }
.hint { font-size: 10.5px; }
.intro { font-size: 12px; margin-bottom: 7px; line-height: 1.4; }
.parse { margin-top: 7px; }
.warn-line { margin-top: 7px; font-size: 11.5px; color: var(--copper); }
.prop-h { margin-top: 10px; font-size: 11.5px; color: var(--copper); font-weight: 700; }
.prop-item { background: #141312; border: 1px solid var(--line-hi); border-radius: 8px; padding: 9px; margin-top: 8px; }
.prop-row { margin-bottom: 6px; }
.prop-row select { width: auto; padding: 3px 6px; font-size: 11px; }
.prop-row select.grow { min-width: 0; }
.prop-body { font-size: 11.5px; margin-top: 5px; white-space: pre-wrap; }
.prop-actions { margin-top: 8px; }
</style>
