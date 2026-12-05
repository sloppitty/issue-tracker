<script lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, reactive, ref, watch } from "vue";

// Kept outside the component: a live update can move an item to another section, which
// re-mounts its card, and an open drawer or half-typed note should survive that.
const openIds = reactive(new Set<number>());
const noteDrafts = reactive(new Map<number, string>());
let typingNoteId: number | null = null; // card unmounted while its note field had focus
</script>

<script setup lang="ts">
import { ago, api, toast, toastError } from "../api";
import { STATUSES, type ItemDto, type Priority, type Relation, type Status } from "../types";

const props = defineProps<{
  item: ItemDto;
  byId: Map<number, ItemDto>;
  projectItems: ItemDto[];
  highlight?: boolean;
}>();
const emit = defineEmits<{ changed: [] }>();

const expanded = computed({
  get: () => openIds.has(props.item.id),
  set: (on) => void (on ? openIds.add(props.item.id) : openIds.delete(props.item.id)),
});
const root = ref<HTMLElement>();
const flash = ref(false);

// Deep-linked from the Overview: open the drawer, scroll into view, pulse once.
watch(
  () => props.highlight,
  async (on) => {
    if (!on) return;
    expanded.value = true;
    flash.value = true;
    await nextTick();
    root.value?.scrollIntoView({ behavior: "smooth", block: "center" });
    setTimeout(() => (flash.value = false), 2200);
  },
  { immediate: true },
);
const armed = ref(false);
const busy = ref(false);
const note = computed({
  get: () => noteDrafts.get(props.item.id) ?? "",
  set: (v) => void (v ? noteDrafts.set(props.item.id, v) : noteDrafts.delete(props.item.id)),
});
const noteInput = ref<HTMLInputElement>();
onBeforeUnmount(() => {
  if (!noteInput.value || document.activeElement !== noteInput.value) return;
  const id = (typingNoteId = props.item.id);
  // Only a re-mount in this same update may take the focus back.
  nextTick(() => typingNoteId === id && (typingNoteId = null));
});
onMounted(() => {
  if (typingNoteId !== props.item.id) return;
  typingNoteId = null;
  noteInput.value?.focus();
});
const linkRel = ref<Relation>("blocks");
const linkTo = ref<number | "">("");

const NEXT_PRI: Record<Priority, Priority> = { p1: "p2", p2: "p3", p3: "p1" };

const cls = computed(() => {
  const i = props.item;
  if (i.item_type === "bug" && i.status !== "done") return "bug";
  if (i.status === "blocked") return "blocked";
  if (i.status === "wip") return "wip";
  if (i.status === "done") return "done";
  return i.item_type === "goal" ? "goal" : "";
});
const parent = computed(() => (props.item.parent_id == null ? undefined : props.byId.get(props.item.parent_id)));
const linkTargets = computed(() =>
  props.projectItems.filter(
    (o) => o.id !== props.item.id && !props.item.links.some((l) => l.to_id === o.id && l.relation === linkRel.value),
  ),
);
const blockedBy = computed(() =>
  props.projectItems.filter((o) => o.links.some((l) => l.to_id === props.item.id && l.relation === "blocks")),
);

/** Wraps a mutation: busy flag, toast on success/error, then tell App to refetch. */
async function mutate(fn: () => Promise<unknown>, okMsg?: string): Promise<boolean> {
  busy.value = true;
  try {
    await fn();
    if (okMsg) toast(okMsg);
    emit("changed");
    return true;
  } catch (e) {
    toastError(e);
    return false;
  } finally {
    busy.value = false;
  }
}

const cyclePri = () => {
  const p = NEXT_PRI[props.item.priority];
  mutate(() => api.patchItem(props.item.id, { priority: p }), `#${props.item.id} → ${p.toUpperCase()}`);
};
async function setStatus(ev: Event) {
  const el = ev.target as HTMLSelectElement;
  const status = el.value as Status;
  const ok = await mutate(() => api.patchItem(props.item.id, { status }), `#${props.item.id} moved to ${status}`);
  if (!ok) el.value = props.item.status; // revert the uncontrolled select on failure
}

let disarm: ReturnType<typeof setTimeout> | undefined;
function del() {
  if (!armed.value) {
    armed.value = true;
    clearTimeout(disarm);
    disarm = setTimeout(() => (armed.value = false), 3500);
    return;
  }
  armed.value = false;
  mutate(() => api.deleteItem(props.item.id), `Deleted #${props.item.id}`);
}

function addNote() {
  const body = note.value.trim();
  if (!body) return;
  mutate(async () => {
    await api.addEvent(props.item.id, body);
    note.value = "";
  }, `Steering note added to #${props.item.id}`);
}

function addLink() {
  if (linkTo.value === "") return;
  const to = linkTo.value;
  mutate(async () => {
    await api.addLink(props.item.id, to, linkRel.value);
    linkTo.value = "";
  }, `#${props.item.id} ${linkRel.value.replace("_", " ")} #${to}`);
}

const removeLink = (to: number, rel: Relation) =>
  mutate(() => api.removeLink(props.item.id, to, rel), `Removed link to #${to}`);

const titleOf = (id: number) => props.byId.get(id)?.title ?? "(missing)";
</script>

<template>
  <div ref="root" class="item-card" :class="[cls, { busy, flash, open: expanded }]" :data-item-id="item.id">
    <div class="ic-head">
      <div class="ic-left">
        <span class="type-tag" :class="`tt-${item.item_type}`">{{ item.item_type }}</span>
        <span class="iid">#{{ item.id }}</span>
        <span class="meta-dot">·</span>
        <span class="agent" :class="{ ai: item.agent && item.agent !== 'human' }">{{ item.agent || "—" }}</span>
        <span class="meta-dot">·</span>
        <span :title="item.updated_at">{{ ago(item.updated_at) }}</span>
      </div>
      <div class="ic-controls">
        <button class="pri-btn" :class="`pri-${item.priority}`" title="Click to cycle priority" :disabled="busy" @click="cyclePri">
          {{ item.priority.toUpperCase() }}
        </button>
        <select
          class="st-sel"
          :class="`st-${item.status}`"
          title="Change status"
          :value="item.status"
          :disabled="busy"
          @change="setStatus"
        >
          <option v-for="s in STATUSES" :key="s" :value="s">{{ s }}</option>
        </select>
        <button class="btn btn-xs btn-danger" :class="{ armed }" :disabled="busy" @click="del">
          {{ armed ? "Confirm?" : "Del" }}
        </button>
      </div>
    </div>

    <div class="ic-title" @click="expanded = !expanded">
      <span>{{ item.title }}</span>
      <span v-if="parent" class="link-pill">under #{{ parent.id }}</span>
      <span
        v-for="l in item.links"
        :key="`${l.relation}-${l.to_id}`"
        class="link-pill"
        :class="{ blk: l.relation === 'blocks' }"
      >{{ l.relation === "blocks" ? "blocks" : "rel" }} #{{ l.to_id }}</span>
      <span v-if="blockedBy.length" class="link-pill blk">blocked by {{ blockedBy.map((b) => `#${b.id}`).join(" ") }}</span>
      <span class="chev muted" :title="expanded ? 'Collapse' : 'Expand notes & links'">
        <span v-if="item.events.length" class="ev-count">{{ item.events.length }} note{{ item.events.length === 1 ? "" : "s" }}</span>
        <span class="chev-i" :class="{ rot: expanded }">▸</span>
      </span>
    </div>

    <div v-if="item.body" class="ic-body">{{ item.body }}</div>

    <div v-if="expanded" class="ic-drawer">
      <div class="sec-h dh">Steering Notes &amp; Events ({{ item.events.length }})</div>
      <div v-for="e in item.events" :key="e.id" class="ev-line">
        <span class="mono muted ev-at" :title="e.created_at">{{ ago(e.created_at) }}</span>
        <span class="mono ev-by">{{ e.actor }}</span>
        <span class="ev-body">{{ e.body }}</span>
      </div>
      <div v-if="!item.events.length" class="muted ev-empty">No notes yet.</div>
      <form class="row note-form" @submit.prevent="addNote">
        <input ref="noteInput" v-model="note" type="text" placeholder="Leave a steering hint for the agent (Enter to save)…" />
        <button class="btn btn-xs btn-primary" :disabled="busy || !note.trim()">Note</button>
      </form>

      <div class="sec-h dh links-h">Links</div>
      <div v-for="l in item.links" :key="`${l.relation}-${l.to_id}`" class="ev-line link-line">
        <span class="mono" :class="l.relation === 'blocks' ? 'blk-txt' : 'muted'">{{ l.relation }}</span>
        <span class="ev-body">#{{ l.to_id }} {{ titleOf(l.to_id) }}</span>
        <button class="btn btn-xs" title="Remove link" :disabled="busy" @click="removeLink(l.to_id, l.relation)">×</button>
      </div>
      <div v-if="!item.links.length" class="muted ev-empty">No links.</div>
      <form class="row note-form" @submit.prevent="addLink">
        <select v-model="linkRel" class="rel-sel">
          <option value="blocks">blocks</option>
          <option value="relates_to">relates to</option>
        </select>
        <select v-model="linkTo" class="grow">
          <option value="">Pick an item…</option>
          <option v-for="o in linkTargets" :key="o.id" :value="o.id">#{{ o.id }} [{{ o.item_type }}] {{ o.title.slice(0, 48) }}</option>
        </select>
        <button class="btn btn-xs" :disabled="busy || linkTo === ''">Link</button>
      </form>
    </div>
  </div>
</template>

<style scoped>
.item-card {
  background: var(--panel); border: 1px solid var(--line); border-radius: 10px; padding: 10px 13px 11px;
  margin-bottom: 7px; transition: border-color 0.12s, opacity 0.12s, box-shadow 0.2s; box-shadow: var(--shadow-sm);
}
.item-card:hover { border-color: var(--line-hi); }
.item-card.open { border-color: var(--line-hi); background: var(--card); }
.item-card.flash { box-shadow: 0 0 0 2px var(--copper), 0 0 24px rgba(224, 142, 69, 0.25); }
.item-card.busy { opacity: 0.6; }
.item-card.bug { border-left: 3px solid var(--red); }
.item-card.wip { border-left: 3px solid var(--copper); }
.item-card.blocked { border-left: 3px solid var(--red); background: rgba(248, 113, 113, 0.04); }
.item-card.done { border-left: 3px solid var(--sage); opacity: 0.68; }
.item-card.done:hover, .item-card.done.open { opacity: 1; }
.item-card.done .ic-title > span:first-child { text-decoration: line-through; text-decoration-color: rgba(158, 148, 136, 0.5); }
.item-card.goal { border-left: 3px solid var(--purple); }

.ic-head { display: flex; justify-content: space-between; align-items: center; gap: 8px; flex-wrap: wrap; margin-bottom: 6px; }
.ic-left { display: flex; align-items: center; gap: 6px; font-family: var(--mono); font-size: 11px; color: var(--muted); min-width: 0; }
.iid { color: #bfb6ab; }
.meta-dot { opacity: 0.5; }
.agent.ai { color: var(--copper); }
.ic-controls { display: flex; align-items: center; gap: 5px; }
.ic-controls select { width: auto; padding: 2px 6px; font-size: 11px; border-radius: 5px; background: var(--card); font-family: var(--mono); cursor: pointer; }
.st-wip { color: var(--copper); border-color: rgba(224, 142, 69, 0.45); }
.st-blocked { color: var(--red); border-color: rgba(248, 113, 113, 0.5); }
.st-done { color: var(--sage); border-color: rgba(74, 222, 128, 0.4); }
.st-idea { color: var(--purple); }
.pri-btn {
  font-family: var(--mono); font-size: 10.5px; font-weight: 700;
  padding: 2px 6px; border-radius: 5px; border: 1px solid var(--line-hi); background: var(--card); cursor: pointer;
}
.pri-p1 { color: var(--red); border-color: rgba(248, 113, 113, 0.5); }
.pri-p2 { color: var(--copper); border-color: rgba(224, 142, 69, 0.45); }
.pri-p3 { color: var(--muted); }

.ic-title { font-weight: 600; font-size: 14px; line-height: 1.35; cursor: pointer; display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
.ic-title:hover > span:first-child { color: #fff; text-decoration: underline; text-decoration-color: var(--line-hi); }
.chev { font-family: var(--mono); font-size: 10.5px; font-weight: 400; margin-left: auto; display: inline-flex; align-items: center; gap: 6px; }
.ev-count { padding: 0 6px; border-radius: 99px; border: 1px solid var(--line); }
.chev-i { display: inline-block; transition: transform 0.15s; }
.chev-i.rot { transform: rotate(90deg); }
.link-pill { font-family: var(--mono); font-size: 10.5px; padding: 1px 6px; border-radius: 4px; background: var(--card); color: var(--muted); border: 1px solid var(--line); font-weight: 400; }
.link-pill.blk { color: #fca5a5; border-color: rgba(248, 113, 113, 0.4); background: var(--red-dim); }
.ic-body { font-size: 12.5px; color: #a89e92; margin-top: 5px; line-height: 1.5; white-space: pre-wrap; }
.item-card:not(.open) .ic-body {
  display: -webkit-box; -webkit-line-clamp: 3; line-clamp: 3; -webkit-box-orient: vertical; overflow: hidden;
}

.ic-drawer { margin-top: 10px; padding-top: 10px; border-top: 1px solid var(--line); }
.dh { margin-bottom: 5px; }
.links-h { margin-top: 12px; }
.ev-line { font-size: 11.5px; color: #cbc3ba; padding: 4px 0; border-bottom: 1px dashed rgba(50, 45, 40, 0.8); display: flex; gap: 8px; align-items: baseline; }
.ev-at { min-width: 58px; }
.ev-by { color: var(--copper); }
.ev-body { flex: 1; white-space: pre-wrap; }
.ev-empty { font-size: 12px; }
.link-line { align-items: center; }
.blk-txt { color: #fca5a5; }
.note-form { margin-top: 8px; }
.rel-sel { width: 110px; flex: none; }
</style>
