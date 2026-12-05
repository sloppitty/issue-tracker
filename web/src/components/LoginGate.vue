<script setup lang="ts">
import { ref } from "vue";
import { api, ApiError } from "../api";

const emit = defineEmits<{ unlocked: [] }>();
const token = ref("");
const busy = ref(false);
const error = ref("");

async function unlock() {
  if (!token.value.trim()) return;
  busy.value = true;
  error.value = "";
  try {
    await api.login(token.value.trim());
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
      <div class="gate-logo"><img src="/logo.svg" alt="" width="32" height="32" /><span class="mono">trk</span></div>
      <h2>Steering Studio is locked</h2>
      <p class="muted">Enter the server's <code class="mono">TRACKER_TOKEN</code> to continue.</p>
      <input v-model="token" type="password" placeholder="TRACKER_TOKEN" autofocus autocomplete="current-password" />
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
  width: 340px; background: var(--panel); border: 1px solid var(--line); border-radius: 12px;
  padding: 22px; display: flex; flex-direction: column; gap: 10px;
  box-shadow: inset 0 3px 0 var(--copper), 0 12px 40px rgba(0, 0, 0, 0.45);
}
.gate-logo { display: flex; align-items: center; gap: 10px; color: var(--copper); font-weight: 800; font-size: 13px; letter-spacing: 0.1em; }
.gate-logo img { display: block; border-radius: 8px; box-shadow: 0 0 0 1px var(--line-hi); }
h2 { font-size: 16px; }
p { font-size: 12.5px; line-height: 1.45; }
code { color: var(--copper); }
.gate-err { color: var(--red); font-size: 12px; }
</style>
