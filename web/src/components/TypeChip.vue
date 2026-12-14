<script setup lang="ts">
import type { ItemType } from "../types";
import TypeIcon from "./TypeIcon.vue";

/** Small pill naming an item's type in its type colour. `quiet` mutes it, e.g. on done items. */
defineProps<{ type: ItemType; quiet?: boolean }>();
</script>

<template>
  <span class="chip" :class="[`type-${type}`, { quiet }]">
    <TypeIcon :type="type" />
    {{ type }}
  </span>
</template>

<style scoped>
.chip {
  display: inline-flex; align-items: center; gap: 4px; vertical-align: 1px;
  padding: 0 7px 0 5px; border-radius: 99px; white-space: nowrap;
  font: 500 11px/16px var(--mono); letter-spacing: 0.01em;
  color: var(--tc);
  background: color-mix(in srgb, var(--tc) 12%, transparent);
  box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--tc) 28%, transparent);
}
.chip :deep(.type-icon) { width: 10px; height: 10px; }
.chip.quiet { color: var(--faint); background: transparent; box-shadow: inset 0 0 0 1px var(--line-hi); }
</style>
