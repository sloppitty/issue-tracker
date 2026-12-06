<script setup lang="ts">
import { ref } from "vue";
import { api, ApiError, auth } from "../api";

const emit = defineEmits<{ unlocked: [] }>();
const token = ref("");
const busy = ref(false);
const error = ref("");

async function unlock() {
  if (!token.value.trim()) return;
  busy.value = true;
  error.value = "";
  try {
    auth.aiEnabled = !!(await api.login(token.value.trim())).ai_enabled;
    token.value = "";
    emit("unlocked");
  } catch (e) {
    error.value = e instanceof ApiError && e.status === 401 ? "Wrong token." : (e as Error).message;
  } finally {
    busy.value = false;
  }
}
</script>

<template>
  <div class="gate">
    <form class="gate-card" @submit.prevent="unlock">
      <div class="brand"><img src="/logo.svg" alt="" width="28" height="28" /><span>trk</span></div>
      <h1>Locked</h1>
      <p>Enter the server's <code class="mono">TRACKER_TOKEN</code> to continue.</p>
      <input
        v-model="token"
        type="password"
        placeholder="TRACKER_TOKEN"
        aria-label="Tracker token"
        autofocus
        autocomplete="current-password"
      />
      <div v-if="error" class="gate-err">{{ error }}</div>
      <button class="btn btn-primary btn-block" :disabled="busy || !token.trim()">
        {{ busy ? "Unlocking…" : "Unlock" }}
      </button>
    </form>
  </div>
</template>

<style scoped>
.gate { min-height: 100vh; display: grid; place-items: center; padding: 20px; }
.gate-card {
  width: 340px; max-width: 100%; background: var(--panel); border: 1px solid var(--line); border-radius: 14px;
  padding: 24px; display: flex; flex-direction: column; gap: 12px; --field: var(--bg);
}
.brand { display: flex; align-items: center; gap: 9px; font: 700 18px var(--display); letter-spacing: -0.02em; }
.brand img { display: block; border-radius: 7px; }
h1 { font: 700 30px/1.1 var(--display); letter-spacing: -0.025em; margin-top: 8px; }
p { font-size: 13px; color: var(--muted); }
code { font-size: 12.5px; color: var(--text); }
.gate-err { color: var(--red); font-size: 13px; }
</style>
