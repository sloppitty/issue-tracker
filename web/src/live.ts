import { api, auth } from "./api";

let source: EventSource | undefined;
let retryTimer: ReturnType<typeof setTimeout> | undefined;

export function stopLive() {
  clearTimeout(retryTimer);
  source?.close();
  source = undefined;
}

/**
 * Subscribes to backend change events (SSE on `/api/events`).
 * `onChange(slug)` fires when that project changed; `onChange(null)` when events may
 * have been missed (every connect and reconnect, or the server dropped some), so the
 * caller should refetch everything.
 */
export function startLive(onChange: (slug: string | null) => void) {
  stopLive();
  const es = (source = new EventSource("/api/events"));
  es.onopen = () => onChange(null);
  es.addEventListener("change", (e) => {
    onChange((JSON.parse((e as MessageEvent<string>).data) as { slug: string | null }).slug);
  });
  es.onerror = () => {
    // The browser reconnects by itself after a dropped connection. An HTTP error
    // (401, or a proxy's 502 while the backend restarts) closes the stream for good.
    if (es.readyState !== EventSource.CLOSED) return;
    retryTimer = setTimeout(async () => {
      const s = await api.authStatus().catch(() => null);
      if (source !== es) return; // stopped or restarted meanwhile
      if (s?.auth_required && !s.authenticated) auth.authenticated = false; // App shows the gate
      else startLive(onChange);
    }, 3000);
  };
}
