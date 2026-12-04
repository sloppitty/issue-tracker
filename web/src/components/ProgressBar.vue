<script setup lang="ts">
import { computed } from "vue";

/** Segmented bar: done (sage) · wip (copper) · blocked (red) · remaining (track). */
const props = withDefaults(
  defineProps<{ total: number; done: number; wip?: number; blocked?: number; height?: number }>(),
  { wip: 0, blocked: 0, height: 6 },
);

const seg = computed(() => {
  const t = Math.max(props.total, 0);
  const w = (n: number) => (t ? `${(Math.min(n, t) / t) * 100}%` : "0%");
  return { done: w(props.done), wip: w(props.wip), blocked: w(props.blocked) };
});
const tip = computed(
  () => `${props.done} done · ${props.wip} wip · ${props.blocked} blocked · ${props.total} total`,
);
</script>

<template>
  <div class="pbar" :style="{ height: `${height}px` }" :title="tip" role="img" :aria-label="tip">
    <span v-if="done" class="s done" :style="{ width: seg.done }"></span>
    <span v-if="wip" class="s wip" :style="{ width: seg.wip }"></span>
    <span v-if="blocked" class="s blocked" :style="{ width: seg.blocked }"></span>
  </div>
</template>

<style scoped>
.pbar { display: flex; width: 100%; background: var(--track); border-radius: 99px; overflow: hidden; gap: 1px; }
.s { height: 100%; transition: width 0.35s ease; }
.done { background: var(--sage); }
.wip { background: var(--copper); }
.blocked { background: var(--red); }
</style>
