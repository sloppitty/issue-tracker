<script lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, reactive, ref, watch } from "vue";

// Kept outside the component: a live update can move an item to another section, which
// re-mounts its card, and an open drawer or half-typed note should survive that.
const openIds = reactive(new Set<number>());
const noteDrafts = reactive(new Map<number, string>());
let typingNoteId: number | null = null; // card unmounted while its note field had focus
</script>

<script setup lang="ts">
import { age, api, toast, toastError } from "../api";
import { STATUSES, isClosed, workerLabel, type ItemDto, type Priority, type Relation, type Status } from "../types";
import TypeChip from "./TypeChip.vue";
import TypeIcon from "./TypeIcon.vue";
import ItemPicker from "./ItemPicker.vue";

/** One row in a `.group` list. Click the title to open notes, links and delete. */
const props = defineProps<{
  item: ItemDto;
  byId: Map<number, ItemDto>;
  projectItems: ItemDto[];
  highlight?: boolean;
  /** Listed under its feature: indented, one-line, no "under #id". */
  nested?: boolean;
}>();
const emit = defineEmits<{ changed: []; jump: [id: number] }>();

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
const linkTo = ref<number | null>(null);

const NEXT_PRI: Record<Priority, Priority> = { p1: "p2", p2: "p3", p3: "p1" };

const openBug = computed(() => props.item.item_type === "bug" && !isClosed(props.item.status));
const closed = computed(() => isClosed(props.item.status));
const worker = computed(() => workerLabel(props.item.machine, props.item.model, props.item.agent));
/** Glyph class: status wins; an untouched bug gets a red ring so it stands out from plain todos. */
const dot = computed(() => {
  const s = props.item.status;
  return openBug.value && s === "todo" ? "bug" : s;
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

/**
 * Why the item is blocked. `trk set <id> blocked "<reason>"` writes a status event and the
 * reason in one transaction, so the reason is the event sharing the status event's timestamp.
 */
const blockedWhy = computed(() => {
  if (props.item.status !== "blocked") return "";
  const ev = props.item.events;
  for (let n = ev.length - 1; n >= 0; n--) {
    if (!/^status \S+ -> blocked$/.test(ev[n].body)) continue;
    const next = ev[n + 1];
    return next && next.created_at === ev[n].created_at ? next.body : "";
  }
  return "";
});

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
async function promote() {
  let created: ItemDto | undefined;
  await mutate(async () => {
    created = await api.promoteItem(props.item.id);
  });
  if (created) toast(`Promoted #${props.item.id} → feature #${created.id}`);
}

const close = (status: "done" | "discarded") =>
  mutate(
    () => api.patchItem(props.item.id, { status }),
    `#${props.item.id} ${status === "done" ? "resolved" : "discarded"}`,
  );

// ---------- pull requests ----------
const prDraft = ref("");
/** `https://github.com/o/r/pull/52` -> `r#52`; anything else passes through. */
const prLabel = (url: string) => url.match(/github\.com\/[^/]+\/([^/]+)\/pull\/(\d+)/)?.slice(1).join("#") ?? url;
function addPrs() {
  // Several URLs at once (a stack) may be separated by spaces, commas or newlines.
  const add = prDraft.value.split(/[\s,]+/).filter(Boolean);
  if (!add.length) return;
  const pr_urls = [...props.item.pr_urls, ...add];
  mutate(async () => {
    await api.patchItem(props.item.id, { pr_urls });
    prDraft.value = "";
  }, add.length === 1 ? `Watching ${prLabel(add[0])}` : `Watching ${add.length} PRs`);
}
const removePr = (url: string) =>
  mutate(
    () => api.patchItem(props.item.id, { pr_urls: props.item.pr_urls.filter((u) => u !== url) }),
    `Stopped watching ${prLabel(url)}`,
  );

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
  }, `Note added to #${props.item.id}`);
}

function addLink() {
  const to = linkTo.value;
  if (to == null) return;
  mutate(async () => {
    await api.addLink(props.item.id, to, linkRel.value);
    linkTo.value = null;
  }, `#${props.item.id} ${linkRel.value.replace("_", " ")} #${to}`);
}

const removeLink = (to: number, rel: Relation) =>
  mutate(() => api.removeLink(props.item.id, to, rel), `Removed link to #${to}`);

const titleOf = (id: number) => props.byId.get(id)?.title ?? "(missing)";

function toggleCard(ev: MouseEvent) {
  const el = ev.target as HTMLElement | null;
  if (el?.closest("button, select, input, textarea, a, .drawer")) return;
  if (window.getSelection()?.toString()) return;
  expanded.value = !expanded.value;
}
</script>

<template>
  <div ref="root" class="it" :class="[item.status, `type-${item.item_type}`, { busy, flash, nested, open: expanded }]" :data-item-id="item.id" @click="toggleCard">
    <span class="dot" :class="dot"></span>

    <div class="main">
      <button class="t" :aria-expanded="expanded" title="Notes and links" @click="expanded = !expanded">
        {{ item.title }}
      </button>
      <div v-if="blockedWhy" class="why">Blocked: {{ blockedWhy }}</div>
      <div v-if="item.body" class="body">{{ item.body }}</div>
      <div class="sub mono">
        <TypeChip :type="item.item_type" :quiet="item.status === 'done'" />
        <span>#{{ item.id }}</span>
        <span v-if="parent && !nested">under <button class="ref" :title="parent.title" @click="emit('jump', parent.id)">#{{ parent.id }}</button></span>
        <span v-for="l in item.links" :key="`${l.relation}-${l.to_id}`">
          {{ l.relation === "blocks" ? "blocks" : "relates to" }}
          <button class="ref" :title="titleOf(l.to_id)" @click="emit('jump', l.to_id)">#{{ l.to_id }}</button>
        </span>
        <span v-if="blockedBy.length" class="c-red">blocked by
          <button v-for="b in blockedBy" :key="b.id" class="ref" :class="{ shut: isClosed(b.status) }" :title="`${b.title} (${b.status})`" @click="emit('jump', b.id)">#{{ b.id }}</button>
        </span>
        <span v-if="item.events.length">{{ item.events.length }} note{{ item.events.length === 1 ? "" : "s" }}</span>
      </div>
      <div v-if="item.pr_urls.length" class="prs mono">
        <span class="prs-h">PRs</span>
        <a v-for="u in item.pr_urls" :key="u" class="pr" :href="u" :title="u" target="_blank" rel="noopener" @click.stop>{{ prLabel(u) }}</a>
      </div>
    </div>

    <div class="r mono">
      <span v-if="worker" class="ag" :class="{ live: item.status === 'wip' }" :title="worker">{{ worker }}</span>
      <span :title="item.updated_at">{{ age(item.updated_at) }}</span>
      <button class="pri" :class="`pri-${item.priority}`" title="Priority: click to cycle" :disabled="busy" @click="cyclePri">
        {{ item.priority.toUpperCase() }}
      </button>
      <button
        v-if="item.item_type === 'idea' && item.status !== 'done'"
        class="promote"
        title="Create a follow-up feature under this idea and mark the idea done"
        :disabled="busy"
        @click="promote"
      >
        Promote
      </button>
      <select class="st" :class="`st-${item.status}`" title="Change status" aria-label="Status" :value="item.status" :disabled="busy" @change="setStatus">
        <option v-for="s in STATUSES" :key="s" :value="s">{{ s }}</option>
      </select>
    </div>

    <div v-if="expanded" class="drawer">
      <div class="d-h">Notes</div>
      <div v-for="e in item.events" :key="e.id" class="ev">
        <span class="mono ev-at" :title="e.created_at">{{ age(e.created_at) }}</span>
        <span class="mono ev-by" :title="workerLabel(e.machine, e.model, e.actor)">{{ workerLabel(e.machine, e.model, e.actor) }}</span>
        <span class="ev-body">{{ e.body }}</span>
      </div>
      <div v-if="!item.events.length" class="none">No notes yet.</div>
      <form class="row d-form" @submit.prevent="addNote">
        <input ref="noteInput" v-model="note" type="text" placeholder="Leave a note for the agent…" aria-label="New note" />
        <button class="btn btn-xs" :disabled="busy || !note.trim()">Add note</button>
      </form>

      <div class="d-h">Pull requests <span class="hint">· marked done once all are merged</span></div>
      <div v-for="u in item.pr_urls" :key="u" class="ev">
        <a class="ev-body mono pr-url" :href="u" target="_blank" rel="noopener">{{ u.replace("https://github.com/", "") }}</a>
        <button class="link-btn" title="Stop watching this PR" :disabled="busy" @click="removePr(u)">Remove</button>
      </div>
      <div v-if="!item.pr_urls.length" class="none">No PRs linked.</div>
      <form class="row d-form" @submit.prevent="addPrs">
        <input
          v-model="prDraft"
          type="text"
          placeholder="https://github.com/owner/repo/pull/123 (paste several for a stack)"
          aria-label="Pull request URLs"
        />
        <button class="btn btn-xs" :disabled="busy || !prDraft.trim()">Watch</button>
      </form>

      <div class="d-h">Links</div>
      <div v-for="l in item.links" :key="`${l.relation}-${l.to_id}`" class="ev">
        <span class="mono ev-at">{{ l.relation.replace("_", " ") }}</span>
        <button class="ev-body ref-row" title="Go to this item" @click="emit('jump', l.to_id)">
          <TypeIcon v-if="byId.get(l.to_id)" :type="byId.get(l.to_id)!.item_type" :class="`type-${byId.get(l.to_id)!.item_type}`" />
          <span class="mono">#{{ l.to_id }}</span> {{ titleOf(l.to_id) }}
        </button>
        <button class="link-btn" title="Remove link" :disabled="busy" @click="removeLink(l.to_id, l.relation)">Remove</button>
      </div>
      <div v-if="!item.links.length" class="none">No links.</div>
      <form class="row d-form" @submit.prevent="addLink">
        <select v-model="linkRel" class="rel" aria-label="Relation">
          <option value="blocks">blocks</option>
          <option value="relates_to">relates to</option>
        </select>
        <ItemPicker v-model="linkTo" class="grow" :items="linkTargets" none="Pick an item…" label="Link target" :disabled="busy" />
        <button class="btn btn-xs" :disabled="busy || linkTo == null">Link</button>
      </form>

      <div class="d-foot">
        <template v-if="!closed">
          <button class="btn btn-xs" title="Mark done now" :disabled="busy" @click="close('done')">Resolve</button>
          <button class="btn btn-xs" title="Close without shipping; kept in history" :disabled="busy" @click="close('discarded')">Discard</button>
        </template>
        <span class="grow"></span>
        <button class="link-btn danger" :class="{ armed }" :disabled="busy" @click="del">
          {{ armed ? "Click again to delete" : "Delete item" }}
        </button>
      </div>
    </div>
  </div>
</template>

<style scoped>
.it {
  display: grid; grid-template-columns: 8px minmax(0, 1fr) auto; gap: 0 12px; align-items: start;
  padding: 12px 16px; transition: background 0.15s, opacity 0.12s; cursor: pointer;
  /* Type accent: a thin rule on the left edge, well clear of the status dot. */
  box-shadow: inset 2px 0 0 color-mix(in srgb, var(--tc) 70%, transparent);
}
.it:not(.open):hover { background: color-mix(in srgb, var(--card) 55%, transparent); }
.it.done { box-shadow: inset 2px 0 0 color-mix(in srgb, var(--tc) 22%, transparent); }
.it + .it { border-top: 1px solid var(--line); }
.it.busy { opacity: 0.6; }
.it.flash { background: var(--copper-dim); }
.it > .dot { margin-top: 7px; }

.t {
  display: block; background: none; border: none; padding: 0; text-align: left; cursor: pointer;
  font-weight: 500; font-size: 14.5px; line-height: 1.4; border-radius: 4px;
}
.t:hover { text-decoration: underline; text-decoration-color: var(--faint); text-underline-offset: 3px; }
.it.done .t, .it.discarded .t { color: var(--muted); text-decoration: line-through; text-decoration-color: var(--faint); }
.it.discarded { opacity: 0.7; }
.why { color: var(--red); font-size: 13px; margin-top: 3px; white-space: pre-wrap; }
.body { color: var(--muted); font-size: 13px; line-height: 1.5; margin-top: 3px; white-space: pre-wrap; }
.it.nested { padding-left: 36px; padding-top: 9px; padding-bottom: 9px; }
.it.nested:not(.open) .body { display: none; }
.it:not(.open) .body { display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden; }
.sub { font-size: 12px; color: var(--faint); margin-top: 3px; }
.sub > span + span::before { content: " · "; color: var(--faint); }
.sub > .chip { margin-right: 8px; }
.sub > .chip + span::before { content: none; }
/* Linked ids jump to that item. */
.ref {
  background: none; border: none; padding: 0; font: inherit; color: inherit; cursor: pointer;
  text-decoration: underline; text-decoration-color: color-mix(in srgb, currentColor 40%, transparent); text-underline-offset: 2px;
}
.ref:hover { color: var(--text); text-decoration-color: currentColor; }
.ref + .ref { margin-left: 4px; }
.ref.shut { text-decoration-line: line-through underline; opacity: 0.7; }
.ref-row {
  display: flex; align-items: baseline; gap: 6px; background: none; border: none; padding: 0;
  font: inherit; color: inherit; text-align: left; cursor: pointer;
}
.ref-row:hover { color: var(--text); text-decoration: underline; text-underline-offset: 2px; }
.ref-row .type-icon { color: var(--tc); align-self: center; }

.r { display: flex; align-items: center; gap: 10px; font-size: 12px; color: var(--faint); white-space: nowrap; padding-top: 1px; }
.ag { color: var(--muted); max-width: 190px; overflow: hidden; text-overflow: ellipsis; }
.ag.live { color: var(--copper); }
.pri { background: none; border: none; color: var(--faint); font: inherit; cursor: pointer; padding: 2px 0; border-radius: 4px; }
.pri:hover:not(:disabled) { color: var(--text); }
.pri-p1 { color: var(--red); font-weight: 600; }
.promote {
  background: transparent; border: 1px solid color-mix(in srgb, var(--type-feature) 45%, transparent);
  border-radius: 99px; padding: 2px 10px; font: inherit; color: var(--type-feature); cursor: pointer;
}
.promote:hover:not(:disabled) { background: color-mix(in srgb, var(--type-feature) 14%, transparent); border-color: var(--type-feature); }
.promote:disabled { opacity: 0.5; cursor: default; }
/* Status pill, tinted with the status hue (same as the dot). */
.st {
  --sc: var(--st-todo);
  appearance: none; width: auto; border-radius: 99px; padding: 2px 10px; font: inherit; cursor: pointer; text-align: center;
  color: var(--sc); border: 1px solid color-mix(in srgb, var(--sc) 40%, transparent);
  background: color-mix(in srgb, var(--sc) 10%, transparent);
}
.st:hover:not(:disabled), .st:focus { border-color: var(--sc); }
.st-todo { background: transparent; border-color: var(--line-hi); }
.st-wip { --sc: var(--st-wip); }
.st-review { --sc: var(--st-review); }
.st-blocked { --sc: var(--st-blocked); }
.st-done { --sc: var(--st-done); background: transparent; }
.st-discarded { --sc: var(--st-discarded); background: transparent; border-style: dashed; }

.drawer { grid-column: 2 / -1; margin-top: 12px; padding-top: 2px; border-top: 1px solid var(--line); cursor: default; }
.d-h { font-size: 12.5px; font-weight: 600; color: var(--muted); margin: 12px 0 4px; }
.ev { display: flex; gap: 10px; align-items: baseline; font-size: 13px; padding: 4px 0; }
.ev-at { flex: none; min-width: 64px; font-size: 12px; color: var(--faint); }
.ev-by { flex: none; min-width: 56px; max-width: 180px; font-size: 12px; color: var(--muted); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.ev-body { flex: 1; min-width: 0; white-space: pre-wrap; overflow-wrap: anywhere; }
.none { font-size: 13px; color: var(--faint); padding: 2px 0; }
.d-form { margin-top: 8px; }
.rel { width: 118px; flex: none; }
.d-foot { margin-top: 14px; display: flex; align-items: center; gap: 8px; }
.d-foot .grow { flex: 1; }
.hint { font-weight: 400; color: var(--faint); }
.prs { display: flex; flex-wrap: wrap; align-items: baseline; gap: 4px 12px; font-size: 12px; margin-top: 4px; }
.prs-h { color: var(--faint); }
.pr { color: var(--copper); text-decoration: none; overflow-wrap: anywhere; }
.pr:hover { text-decoration: underline; }
.pr-url { color: var(--text); font-size: 12.5px; text-decoration: none; }
.pr-url:hover { text-decoration: underline; }

@media (max-width: 640px) {
  .it { grid-template-columns: 8px minmax(0, 1fr); }
  .r, .drawer { grid-column: 2; }
  .r { margin-top: 8px; flex-wrap: wrap; }
}
</style>
