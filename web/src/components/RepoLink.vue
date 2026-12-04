<script setup lang="ts">
import { computed } from "vue";
import { repoHref, repoLabel } from "../links";

const props = defineProps<{ repo: string }>();
const href = computed(() => repoHref(props.repo));
const label = computed(() => repoLabel(props.repo));
</script>

<template>
  <a
    v-if="href"
    class="repo-link mono"
    :href="href"
    target="_blank"
    rel="noopener noreferrer"
    :title="`Open ${href} in a new tab`"
    @click.stop
  >
    <span class="rl-text">{{ label }}</span>
    <svg class="rl-icon" viewBox="0 0 16 16" width="11" height="11" aria-hidden="true">
      <path
        d="M9.5 2.5h4v4M13.5 2.5 7.5 8.5M12 9.5v3a1 1 0 0 1-1 1H3.5a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1h3"
        fill="none"
        stroke="currentColor"
        stroke-width="1.5"
        stroke-linecap="round"
        stroke-linejoin="round"
      />
    </svg>
  </a>
  <span v-else class="repo-link none mono">{{ repo ? label : "no repo" }}</span>
</template>

<style scoped>
.repo-link {
  display: inline-flex; align-items: center; gap: 4px; min-width: 0; max-width: 100%;
  font-size: 11.5px; color: var(--muted); text-decoration: none; border-radius: 4px;
}
a.repo-link:hover { color: var(--copper); }
a.repo-link:hover .rl-text { text-decoration: underline; text-underline-offset: 2px; }
.rl-text { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.rl-icon { flex: none; opacity: 0.75; }
.none { opacity: 0.7; }
</style>
