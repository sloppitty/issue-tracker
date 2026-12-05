<script setup lang="ts">
import type { ItemType } from "../types";

/** Small pill naming an item's type in its type colour. `quiet` mutes it, e.g. on done items. */
defineProps<{ type: ItemType; quiet?: boolean }>();
</script>

<template>
  <span class="chip" :class="[`type-${type}`, { quiet }]">
    <svg viewBox="0 0 12 12" aria-hidden="true">
      <path v-if="type === 'goal'" d="M3 11V1.5h6.5L8 4l1.5 2.5H3" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linejoin="round" />
      <g v-else-if="type === 'idea'" fill="none" stroke="currentColor" stroke-width="1.35" stroke-linecap="round" stroke-linejoin="round">
        <path d="M4.3 8.1a3.2 3.2 0 1 1 3.4 0c-.4.3-.7.8-.7 1.3H5c0-.5-.3-1-.7-1.3z" />
        <path d="M4.8 11h2.4" />
      </g>
      <path v-else-if="type === 'feature'" d="M6 .8l1.3 3.9L11.2 6 7.3 7.3 6 11.2 4.7 7.3.8 6l3.9-1.3z" fill="currentColor" />
      <path v-else-if="type === 'task'" d="M2 6.4l2.6 2.5L10 3.2" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" />
      <g v-else fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round">
        <ellipse cx="6" cy="7.2" rx="2.6" ry="3.3" fill="currentColor" stroke="none" />
        <path d="M4.4 2.2l1 1.3M7.6 2.2l-1 1.3M1.3 5.6h1.6M9.1 5.6h1.6M1.3 9h1.6M9.1 9h1.6" />
      </g>
    </svg>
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
svg { width: 10px; height: 10px; flex: none; }
.chip.quiet { color: var(--faint); background: transparent; box-shadow: inset 0 0 0 1px var(--line-hi); }
</style>
