<script setup lang="ts">
import { ITEM_TYPES, type ItemType } from "../types";
import TypeIcon from "./TypeIcon.vue";

/** Segmented type control: the selected type shows its name, the rest just their icon. */
const model = defineModel<ItemType>({ required: true });

function onKey(e: KeyboardEvent) {
  const step = e.key === "ArrowRight" || e.key === "ArrowDown" ? 1 : e.key === "ArrowLeft" || e.key === "ArrowUp" ? -1 : 0;
  if (!step) return;
  e.preventDefault();
  const i = ITEM_TYPES.indexOf(model.value);
  model.value = ITEM_TYPES[(i + step + ITEM_TYPES.length) % ITEM_TYPES.length];
  ((e.currentTarget as HTMLElement).querySelector(`[data-t="${model.value}"]`) as HTMLElement | null)?.focus();
}
</script>

<template>
  <div class="seg" role="radiogroup" aria-label="Type" @keydown="onKey">
    <button
      v-for="t in ITEM_TYPES"
      :key="t"
      type="button"
      role="radio"
      :data-t="t"
      :class="[`type-${t}`, { on: t === model }]"
      :aria-checked="t === model"
      :aria-label="t"
      :title="t"
      :tabindex="t === model ? 0 : -1"
      @click="model = t"
    >
      <TypeIcon :type="t" />
      <span v-if="t === model">{{ t }}</span>
    </button>
  </div>
</template>

<style scoped>
.seg {
  display: inline-flex; align-self: flex-start; gap: 2px; padding: 2px; border-radius: 9px;
  background: var(--field, var(--panel)); box-shadow: inset 0 0 0 1px var(--line-hi);
}
button {
  display: inline-flex; align-items: center; gap: 5px; padding: 4px 8px; border: none; border-radius: 7px;
  background: transparent; color: var(--tc); opacity: 0.55; cursor: pointer;
  font: 500 12px var(--mono); transition: opacity 0.12s, background 0.12s;
}
button:hover { opacity: 1; }
button.on {
  opacity: 1;
  background: color-mix(in srgb, var(--tc) 14%, transparent);
  box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--tc) 30%, transparent);
}
</style>
