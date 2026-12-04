<script setup lang="ts">
import { computed, ref } from "vue";
import { ago, api, toast, toastError } from "../api";
import { STATUSES, type ItemDto, type Priority, type Relation, type Status } from "../types";

const props = defineProps<{ item: ItemDto; byId: Map<number, ItemDto>; projectItems: ItemDto[] }>();
const emit = defineEmits<{ changed: [] }>();

const expanded = ref(false);
const armed = ref(false);
const busy = ref(false);
const note = ref("");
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
  <div class="item-card" :class="[cls, { busy }]">
    <div class="ic-head">
      <div class="ic-left">
        <span>#{{ item.id }}</span>
        <span class="type-tag" :class="`tt-${item.item_type}`">{{ item.item_type }}</span>
        <span>{{ item.agent || "—" }} · {{ ago(item.updated_at) }}</span>
      </div>
      <div class="ic-controls">
        <button class="pri-btn" :class="`pri-${item.priority}`" title="Click to cycle priority" :disabled="busy" @click="cyclePri">
          {{ item.priority.toUpperCase() }}
        </button>
        <select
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
      <span class="chev muted">{{ expanded ? "▾" : "▸" }} {{ item.events.length || "" }}</span>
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
        <input v-model="note" type="text" placeholder="Leave a steering hint for the agent (Enter to save)…" />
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
  background: var(--panel); border: 1px solid var(--line); border-radius: 10px; padding: 11px 13px;
  margin-bottom: 8px; transition: border-color 0.12s, opacity 0.12s;
}
.item-card:hover { border-color: var(--line-hi); }
.item-card.busy { opacity: 0.6; }
.item-card.bug { border-left: 3px solid var(--red); }
.item-card.wip { border-left: 3px solid var(--copper); }
.item-card.blocked { border-left: 3px solid var(--red); background: rgba(248, 113, 113, 0.04); }
.item-card.done { border-left: 3px solid var(--sage); opacity: 0.74; }
.item-card.goal { border-left: 3px solid var(--purple); }

.ic-head { display: flex; justify-content: space-between; align-items: center; gap: 8px; flex-wrap: wrap; margin-bottom: 6px; }
.ic-left { display: flex; align-items: center; gap: 7px; font-family: var(--mono); font-size: 11px; color: var(--muted); }
.ic-controls { display: flex; align-items: center; gap: 5px; }
.ic-controls select { width: auto; padding: 2px 6px; font-size: 11px; border-radius: 5px; background: var(--card); }
.pri-btn {
  font-family: var(--mono); font-size: 10.5px; font-weight: 700;
  padding: 2px 6px; border-radius: 5px; border: 1px solid var(--line-hi); background: var(--card); cursor: pointer;
}
.pri-p1 { color: var(--red); border-color: rgba(248, 113, 113, 0.5); }
.pri-p2 { color: var(--copper); border-color: rgba(224, 142, 69, 0.45); }
.pri-p3 { color: var(--muted); }

.ic-title { font-weight: 600; font-size: 13.5px; cursor: pointer; display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
.ic-title:hover > span:first-child { color: #fff; text-decoration: underline; text-decoration-color: var(--line-hi); }
.chev { font-family: var(--mono); font-size: 10.5px; font-weight: 400; margin-left: auto; }
.link-pill { font-family: var(--mono); font-size: 10.5px; padding: 1px 6px; border-radius: 4px; background: var(--card); color: var(--muted); border: 1px solid var(--line); font-weight: 400; }
.link-pill.blk { color: #fca5a5; border-color: rgba(248, 113, 113, 0.4); background: var(--red-dim); }
.ic-body { font-size: 12.5px; color: var(--muted); margin-top: 4px; line-height: 1.45; white-space: pre-wrap; }

.ic-drawer { margin-top: 10px; padding-top: 10px; border-top: 1px solid var(--line); }
.dh { margin-bottom: 5px; }
.links-h { margin-top: 12px; }
.ev-line { font-size: 11.5px; color: #cbc3ba; padding: 3px 0; display: flex; gap: 8px; align-items: baseline; }
.ev-at { min-width: 58px; }
.ev-by { color: var(--copper); }
.ev-body { flex: 1; white-space: pre-wrap; }
.ev-empty { font-size: 12px; }
.link-line { align-items: center; }
.blk-txt { color: #fca5a5; }
.note-form { margin-top: 8px; }
.rel-sel { width: 110px; flex: none; }
</style>
