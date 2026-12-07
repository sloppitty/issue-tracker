<script setup lang="ts">
import { computed, onMounted, reactive, ref } from "vue";
import { api, auth, toast, toastError } from "../api";
import type { AiProbe, AiTestResponse, SettingsResponse } from "../types";

type Kind = "bool" | "text" | "url" | "secret" | "secs" | "float";
interface Field { key: string; label: string; kind: Kind; hint?: string; placeholder?: string }
interface Section { title: string; blurb: string; fields: Field[] }

const sections: Section[] = [
  {
    title: "AI",
    blurb: "Any OpenAI-compatible endpoint (Ollama, LM Studio, vLLM, OpenAI…). Used for project summaries and the draft studio.",
    fields: [
      { key: "ai_enabled", label: "Enabled", kind: "bool", hint: "Off uses the built-in fallbacks" },
      { key: "ai_base_url", label: "Base URL", kind: "url", placeholder: "http://localhost:11434/v1", hint: "Include the version path; /chat/completions is appended" },
      { key: "ai_model", label: "Model", kind: "text", placeholder: "default" },
      { key: "ai_api_key", label: "API key", kind: "secret", hint: "Leave empty for local models" },
      { key: "ai_temperature", label: "Temperature", kind: "float", hint: "0 to 2" },
      { key: "ai_timeout_secs", label: "Timeout", kind: "secs", hint: "Per request" },
      { key: "summary_delay_secs", label: "Summary delay", kind: "secs", hint: "Quiet period after a change before the summary is regenerated" },
    ],
  },
  {
    title: "GitHub",
    blurb: "Closes items when their linked PRs merge and syncs project versions from releases.",
    fields: [
      { key: "github_token", label: "Token", kind: "secret", hint: "Read-only; needed for private repos and higher rate limits" },
      { key: "pr_poll_secs", label: "PR poll", kind: "secs", hint: "At least 60" },
      { key: "release_poll_secs", label: "Release poll", kind: "secs", hint: "At least 300" },
    ],
  },
];

const data = ref<SettingsResponse>();
const loadError = ref("");
/** Form values. For secrets: "" = unchanged, unless the key is in `cleared`. */
const draft = reactive<Record<string, string>>({});
const cleared = reactive(new Set<string>());
const saving = ref(false);

function reset(res: SettingsResponse) {
  data.value = res;
  auth.aiEnabled = res.ai_enabled;
  cleared.clear();
  for (const [k, v] of Object.entries(res.values)) draft[k] = v.value;
}

async function load() {
  try {
    reset(await api.settings());
    loadError.value = "";
  } catch (e) {
    loadError.value = e instanceof Error ? e.message : String(e);
  }
}
onMounted(load);

const val = (k: string) => data.value?.values[k];
const isDirty = (k: string) => {
  const v = val(k);
  if (!v) return false;
  return v.secret ? draft[k] !== "" || cleared.has(k) : draft[k].trim() !== v.value;
};
const patch = computed(() => {
  const out: Record<string, string> = {};
  for (const k of Object.keys(draft)) if (isDirty(k)) out[k] = draft[k].trim();
  return out;
});
const dirtyCount = computed(() => Object.keys(patch.value).length);

async function save() {
  saving.value = true;
  try {
    reset(await api.saveSettings(patch.value));
    toast("Settings saved");
  } catch (e) {
    toastError(e);
  } finally {
    saving.value = false;
  }
}

/** Drops the saved value so the env var or default takes over again. */
async function useFallback(k: string) {
  try {
    reset(await api.saveSettings({ [k]: null }));
    toast(`${k} now follows ${val(k)?.source === "env" ? val(k)?.env : "the default"}`);
  } catch (e) {
    toastError(e);
  }
}

function clearSecret(k: string) {
  draft[k] = "";
  cleared.add(k);
}

function sourceLabel(k: string) {
  const v = val(k);
  if (!v) return "";
  if (v.source === "settings") return "saved here";
  if (v.source === "env") return `from ${v.env}`;
  return "default";
}

// ---------- AI probe: test the form's (possibly unsaved) values ----------
const probe = (): AiProbe => {
  const p: AiProbe = { base_url: draft.ai_base_url.trim(), model: draft.ai_model.trim() };
  if (draft.ai_api_key !== "" || cleared.has("ai_api_key")) p.api_key = draft.ai_api_key.trim();
  return p;
};
const testing = ref(false);
const testResult = ref<AiTestResponse>();
async function test() {
  testing.value = true;
  testResult.value = undefined;
  try {
    testResult.value = await api.testAi(probe());
  } catch (e) {
    toastError(e);
  } finally {
    testing.value = false;
  }
}

const models = ref<string[]>([]);
const loadingModels = ref(false);
async function loadModels() {
  loadingModels.value = true;
  try {
    models.value = await api.aiModels(probe());
    toast(models.value.length ? `${models.value.length} models found` : "The endpoint listed no models");
  } catch (e) {
    toastError(e);
  } finally {
    loadingModels.value = false;
  }
}

const rate = computed(() => data.value?.github_rate);
</script>

<template>
  <div class="settings">
    <header class="s-head">
      <h1>Settings</h1>
      <p class="muted">
        Saved here, values override the server's env vars and apply right away, no restart.
        Reset a field to follow the env var again.
      </p>
    </header>

    <p v-if="loadError" class="c-red mono">{{ loadError }} <button class="link-btn" @click="load">Retry</button></p>
    <p v-else-if="!data" class="quiet">Loading settings…</p>

    <form v-else @submit.prevent="save">
      <section v-for="s in sections" :key="s.title" class="sec">
        <div class="sec-top">
          <h2>{{ s.title }}</h2>
          <span v-if="s.title === 'AI'" class="state" :class="data.ai_enabled ? 'c-sage' : 'muted'">
            {{ data.ai_enabled ? "● active" : "○ inactive" }}
          </span>
          <span v-else-if="rate" class="state mono muted">{{ rate[0] }} / {{ rate[1] }} requests left</span>
        </div>
        <p class="blurb">{{ s.blurb }}</p>

        <div v-for="f in s.fields" :key="f.key" class="field" :class="{ dirty: isDirty(f.key) }">
          <label :for="`set-${f.key}`">{{ f.label }}</label>
          <div class="ctl">
            <label v-if="f.kind === 'bool'" class="toggle">
              <input
                :id="`set-${f.key}`"
                type="checkbox"
                :checked="draft[f.key] === 'true'"
                @change="draft[f.key] = ($event.target as HTMLInputElement).checked ? 'true' : 'false'"
              />
              <span>{{ draft[f.key] === "true" ? "On" : "Off" }}</span>
            </label>

            <div v-else-if="f.kind === 'secret'" class="row">
              <input
                :id="`set-${f.key}`"
                v-model="draft[f.key]"
                type="password"
                autocomplete="off"
                :placeholder="cleared.has(f.key) ? 'Will be cleared on save' : val(f.key)?.is_set ? '•••••••• set (type to replace)' : 'Not set'"
              />
              <button
                v-if="val(f.key)?.is_set && !cleared.has(f.key)"
                type="button"
                class="link-btn danger"
                title="Save an empty value, overriding any env var"
                @click="clearSecret(f.key)"
              >Clear</button>
            </div>

            <div v-else-if="f.key === 'ai_model'" class="row">
              <input :id="`set-${f.key}`" v-model="draft[f.key]" type="text" list="ai-models" :placeholder="f.placeholder" />
              <datalist id="ai-models"><option v-for="m in models" :key="m" :value="m" /></datalist>
              <button type="button" class="btn btn-xs" :disabled="loadingModels" @click="loadModels">
                {{ loadingModels ? "Loading…" : "List models" }}
              </button>
            </div>

            <div v-else class="row">
              <input
                :id="`set-${f.key}`"
                v-model="draft[f.key]"
                type="text"
                :inputmode="f.kind === 'secs' ? 'numeric' : f.kind === 'float' ? 'decimal' : undefined"
                :placeholder="f.placeholder"
                :class="{ short: f.kind === 'secs' || f.kind === 'float' }"
              />
              <span v-if="f.kind === 'secs'" class="unit muted">seconds</span>
            </div>

            <div class="meta">
              <span v-if="f.hint">{{ f.hint }}</span>
              <span class="src" :class="val(f.key)?.source">{{ sourceLabel(f.key) }}</span>
              <button
                v-if="val(f.key)?.source === 'settings'"
                type="button"
                class="link-btn"
                :title="val(f.key)?.env_set ? `Use ${val(f.key)?.env} from the env again` : 'Use the built-in default again'"
                @click="useFallback(f.key)"
              >{{ val(f.key)?.env_set ? "Use env" : "Use default" }}</button>
            </div>
          </div>
        </div>

        <div v-if="s.title === 'AI'" class="probe">
          <button type="button" class="btn btn-xs" :disabled="testing" @click="test">
            {{ testing ? "Testing…" : "Test connection" }}
          </button>
          <span v-if="testResult?.ok" class="c-sage">Connected in {{ testResult.latency_ms }} ms, replied “{{ testResult.reply }}”</span>
          <span v-else-if="testResult" class="c-red">{{ testResult.error }}</span>
          <span v-else class="muted">Uses the values in the form, saved or not.</span>
        </div>
      </section>

      <section class="sec">
        <h2>Server</h2>
        <div class="field">
          <label>Dashboard auth</label>
          <div class="ctl">
            <span>{{ data.auth_required ? "Token required" : "Open (no TRACKER_TOKEN)" }}</span>
            <div class="meta"><span>TRACKER_TOKEN is env-only, so a typo here can't lock you out.</span></div>
          </div>
        </div>
      </section>

      <div class="bar">
        <span class="muted">{{ dirtyCount ? `${dirtyCount} unsaved change${dirtyCount === 1 ? "" : "s"}` : "No changes" }}</span>
        <button type="button" class="btn" :disabled="!dirtyCount || saving" @click="reset(data)">Discard</button>
        <button type="submit" class="btn btn-primary" :disabled="!dirtyCount || saving">{{ saving ? "Saving…" : "Save" }}</button>
      </div>
    </form>
  </div>
</template>

<style scoped>
.settings { max-width: 760px; }
.s-head h1 { font: 700 26px/1.2 var(--display); letter-spacing: -0.02em; }
.s-head p { margin: 6px 0 22px; font-size: 13px; max-width: 60ch; }
.sec { background: var(--panel); border: 1px solid var(--line); border-radius: 14px; padding: 16px 18px 10px; margin-bottom: 14px; --field: var(--bg); }
.sec-top { display: flex; justify-content: space-between; align-items: baseline; gap: 12px; }
.sec h2 { font: 600 16px var(--display); margin-bottom: 4px; }
.state { font-size: 12.5px; }
.blurb { font-size: 12.5px; color: var(--faint); margin-bottom: 8px; }
.field { display: grid; grid-template-columns: 150px minmax(0, 1fr); gap: 14px; padding: 10px 0; border-top: 1px solid var(--line); }
.field > label { color: var(--muted); font-size: 13px; padding-top: 7px; }
.field.dirty > label { color: var(--copper); }
.field.dirty > label::after { content: " •"; }
.ctl { min-width: 0; }
.ctl .row { gap: 10px; }
.ctl input.short { max-width: 130px; }
.unit { font-size: 12.5px; }
.toggle { display: inline-flex; align-items: center; gap: 8px; cursor: pointer; padding-top: 6px; }
.meta { display: flex; flex-wrap: wrap; gap: 4px 12px; margin-top: 5px; font-size: 12px; color: var(--faint); }
.meta .link-btn { font-size: 12px; }
.src { font-family: var(--mono); font-size: 11.5px; }
.src.settings { color: var(--copper); }
.probe { display: flex; align-items: center; gap: 12px; padding: 12px 0 8px; border-top: 1px solid var(--line); font-size: 12.5px; flex-wrap: wrap; }
.probe span { overflow-wrap: anywhere; }
.bar {
  position: sticky; bottom: 0; display: flex; justify-content: flex-end; align-items: center; gap: 10px;
  padding: 12px 0; background: var(--bg); border-top: 1px solid var(--line); font-size: 13px;
}
.bar > span { margin-right: auto; }
@media (max-width: 640px) {
  .field { grid-template-columns: minmax(0, 1fr); gap: 4px; }
  .field > label { padding-top: 0; }
}
</style>
