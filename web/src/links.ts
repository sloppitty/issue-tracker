const SCHEME = /^([a-z][a-z0-9+.-]*):/i;

/**
 * Turn a stored repo string into a safe external URL.
 *
 * The server normalizes remotes to `host/owner/repo` (e.g. `github.com/ops/issue-tracker`),
 * so the common case just gets `https://` prepended. Existing `http(s)://` URLs are kept,
 * any other scheme (`javascript:`, `data:`, `ssh:`…) or unparsable input returns `null`.
 */
export function repoHref(repo: string | null | undefined): string | null {
  const s = (repo ?? "").trim();
  if (!s || /\s/.test(s)) return null;

  const m = SCHEME.exec(s);
  // `host:22/path` looks like a scheme to the regex but is really host:port.
  const hasScheme = m !== null && !/^\d/.test(s.slice(m[0].length));
  if (hasScheme && !/^https?$/i.test(m[1])) return null;

  try {
    const u = new URL(hasScheme ? s : `https://${s}`);
    if ((u.protocol !== "https:" && u.protocol !== "http:") || !u.hostname) return null;
    u.username = "";
    u.password = "";
    return u.href;
  } catch {
    return null;
  }
}

/** Display form of a repo: no scheme, no trailing slash. */
export function repoLabel(repo: string): string {
  return repo.trim().replace(/^https?:\/\//i, "").replace(/\/+$/, "");
}
