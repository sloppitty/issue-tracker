<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, ref, watch } from "vue";
import type { ItemDto } from "../types";
import TypeIcon from "./TypeIcon.vue";

/**
 * Item dropdown that shows each option's type icon, which a native <select> can't.
 * Opens a filterable list; arrows move, Enter picks, Escape closes.
 */
const props = defineProps<{
  items: Pick<ItemDto, "id" | "item_type" | "title">[];
  /** Label for "nothing picked"; also offered as the first option. */
  none: string;
  label: string;
  disabled?: boolean;
}>();
const model = defineModel<number | null>({ required: true });

const open = ref(false);
const query = ref("");
const active = ref(0);
const trigger = ref<HTMLButtonElement>();
const input = ref<HTMLInputElement>();
const listEl = ref<HTMLElement>();
const pos = ref({ top: 0, bottom: 0, left: 0, width: 0, up: false });
const uid = `ip-${Math.random().toString(36).slice(2, 8)}`;

const selected = computed(() => props.items.find((i) => i.id === model.value));
type Opt = { id: number | null; item?: (typeof props.items)[number] };
const options = computed<Opt[]>(() => {
  const q = query.value.trim().toLowerCase();
  const hits = props.items.filter((i) => !q || i.title.toLowerCase().includes(q) || `#${i.id}`.includes(q));
  return [...(q ? [] : [{ id: null }]), ...hits.map((item) => ({ id: item.id, item }))];
});
watch(query, () => (active.value = 0));

async function show() {
  if (props.disabled) return;
  const r = trigger.value!.getBoundingClientRect();
  const up = r.bottom + 300 > window.innerHeight && r.top > 300;
  pos.value = { top: r.bottom + 4, bottom: window.innerHeight - r.top + 4, left: r.left, width: Math.max(r.width, 260), up };
  query.value = "";
  active.value = Math.max(0, options.value.findIndex((o) => o.id === model.value));
  open.value = true;
  await nextTick();
  input.value?.focus();
  scrollActive();
}
function hide(refocus = true) {
  open.value = false;
  if (refocus) trigger.value?.focus();
}
function pick(o: Opt) {
  model.value = o.id;
  hide();
}
function scrollActive() {
  nextTick(() => listEl.value?.querySelector(".on")?.scrollIntoView({ block: "nearest" }));
}
function onKey(e: KeyboardEvent) {
  const n = options.value.length;
  if (e.key === "ArrowDown" || e.key === "ArrowUp") {
    e.preventDefault();
    if (n) active.value = (active.value + (e.key === "ArrowDown" ? 1 : -1) + n) % n;
    scrollActive();
  } else if (e.key === "Enter") {
    e.preventDefault();
    const o = options.value[active.value];
    if (o) pick(o);
  } else if (e.key === "Escape") {
    e.preventDefault();
    e.stopPropagation();
    hide();
  } else if (e.key === "Tab") {
    hide(false);
  }
}
function onTriggerKey(e: KeyboardEvent) {
  if (e.key === "ArrowDown" || e.key === "ArrowUp") {
    e.preventDefault();
    show();
  }
}

// The list is position: fixed, so close it rather than let it drift on scroll or resize.
const close = () => open.value && hide(false);
const outside = (e: PointerEvent) => {
  const t = e.target as Node;
  if (open.value && !listEl.value?.parentElement?.contains(t) && !trigger.value?.contains(t)) hide(false);
};
watch(open, (on) => {
  const fn = on ? window.addEventListener : window.removeEventListener;
  fn("resize", close);
  fn("scroll", close, true);
  fn("pointerdown", outside as EventListener, true);
});
onBeforeUnmount(() => {
  window.removeEventListener("resize", close);
  window.removeEventListener("scroll", close, true);
  window.removeEventListener("pointerdown", outside as EventListener, true);
});
</script>

<template>
  <div class="ip">
  <button
    ref="trigger"
    type="button"
    class="pick"
    :class="{ empty: !selected }"
    :disabled="disabled"
    :aria-label="label"
    aria-haspopup="listbox"
    :aria-expanded="open"
    @click="open ? hide() : show()"
    @keydown="onTriggerKey"
  >
    <template v-if="selected">
      <TypeIcon :type="selected.item_type" :class="`type-${selected.item_type}`" />
      <span class="id mono">#{{ selected.id }}</span>
      <span class="tt">{{ selected.title }}</span>
    </template>
    <span v-else class="tt">{{ none }}</span>
  </button>

  <Teleport to="body">
    <div
      v-if="open"
      class="ip-pop"
      :style="{
        left: `${pos.left}px`,
        width: `${pos.width}px`,
        ...(pos.up ? { bottom: `${pos.bottom}px` } : { top: `${pos.top}px` }),
      }"
    >
      <input
        ref="input"
        v-model="query"
        type="text"
        placeholder="Filter by title or #id"
        role="combobox"
        aria-autocomplete="list"
        :aria-controls="uid"
        :aria-activedescendant="`${uid}-${active}`"
        aria-expanded="true"
        :aria-label="label"
        @keydown="onKey"
      />
      <ul :id="uid" ref="listEl" role="listbox" :aria-label="label">
        <li
          v-for="(o, n) in options"
          :id="`${uid}-${n}`"
          :key="o.id ?? 'none'"
          role="option"
          :aria-selected="o.id === model"
          :class="{ on: n === active, sel: o.id === model }"
          @pointerenter="active = n"
          @click="pick(o)"
        >
          <template v-if="o.item">
            <TypeIcon :type="o.item.item_type" :class="`type-${o.item.item_type}`" :title="o.item.item_type" />
            <span class="id mono">#{{ o.item.id }}</span>
            <span class="tt">{{ o.item.title }}</span>
          </template>
          <span v-else class="tt none">{{ none }}</span>
        </li>
        <li v-if="!options.length" class="empty-row">No matches.</li>
      </ul>
    </div>
  </Teleport>
  </div>
</template>

<style scoped>
.ip { min-width: 0; }
.ip.sm .pick { padding: 4px 26px 4px 8px; font-size: 12px; background-position: right 8px center; }
.pick {
  display: flex; align-items: center; gap: 7px; width: 100%; min-width: 0;
  background: var(--field, var(--panel)); border: 1px solid var(--line); border-radius: 9px;
  padding: 7px 30px 7px 10px; font-size: 13px; text-align: left; cursor: pointer;
  background-image: url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='12' height='12' viewBox='0 0 12 12' fill='none' stroke='%23a69b8f' stroke-width='1.6' stroke-linecap='round' stroke-linejoin='round'%3E%3Cpath d='M2.5 4.5 6 8l3.5-3.5'/%3E%3C/svg%3E");
  background-repeat: no-repeat; background-position: right 10px center; background-size: 12px 12px;
}
.pick:hover:not(:disabled) { border-color: var(--line-hi); }
.pick:focus, .pick[aria-expanded="true"] { border-color: var(--muted); }
.pick:disabled { opacity: 0.5; cursor: default; }
.pick.empty .tt { color: var(--muted); }
.tt { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; line-height: 1.45; }
.id { font-size: 11px; color: var(--faint); flex: none; }
.type-icon { color: var(--tc); }

.ip-pop {
  position: fixed; z-index: 50; max-width: min(420px, calc(100vw - 16px));
  background: var(--panel); border: 1px solid var(--line-hi); border-radius: 10px;
  box-shadow: 0 12px 32px rgba(0, 0, 0, 0.45); padding: 4px; display: flex; flex-direction: column; gap: 4px;
}
.ip-pop input { --field: var(--bg); }
ul { list-style: none; max-height: 248px; overflow-y: auto; }
li {
  display: flex; align-items: center; gap: 7px; padding: 6px 8px; border-radius: 6px;
  font-size: 12.5px; color: var(--text); cursor: pointer;
}
li.on { background: var(--card); }
li.sel .tt { font-weight: 600; }
li .none { color: var(--muted); }
.empty-row { color: var(--faint); cursor: default; }
</style>
