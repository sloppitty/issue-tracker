<script setup lang="ts">
import type { ProjectStats } from "../types";

/** One-line health of a project: what's stuck, what's broken, what's moving. */
defineProps<{ stats: ProjectStats }>();
</script>

<template>
  <span class="ps">
    <span v-if="stats.blocked" class="c-red">{{ stats.blocked }} blocked</span>
    <span v-if="stats.open_bugs" class="c-red">{{ stats.open_bugs }} bug{{ stats.open_bugs === 1 ? "" : "s" }}</span>
    <span v-if="stats.wip" class="c-copper">{{ stats.wip }} in flight</span>
    <template v-if="!stats.blocked && !stats.open_bugs && !stats.wip">
      <span v-if="!stats.total">no items yet</span>
      <span v-else-if="stats.done === stats.total" class="c-sage">{{ stats.unreleased ? `all done, ${stats.unreleased} unreleased` : "all shipped" }}</span>
      <span v-else>{{ stats.total - stats.done }} open</span>
    </template>
  </span>
</template>

<style scoped>
.ps { color: var(--muted); }
.ps > span + span::before { content: " · "; color: var(--faint); }
</style>
