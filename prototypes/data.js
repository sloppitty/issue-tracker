// Shared dataset and helpers for all 10 issue-tracker dashboard prototypes

window.TRACKER_DATA = {
  generatedAt: "2026-12-04 17:45 UTC",
  projects: [
    {
      slug: "issue-tracker",
      name: "issue-tracker",
      repo: "github.com/ops/issue-tracker",
      host: "falcon",
      version: "v0.1.0",
      nextVersion: "v0.2.0",
      health: "active",
      lastActivity: "4m ago",
      tokenBriefSize: 58,
      summary: "Axum HTTP core and SQLite schema are live on falcon. CLI brief/set commands are in progress; one SSH remote parsing bug blocks cross-server auto-detect."
    },
    {
      slug: "media-sync",
      name: "media-sync",
      repo: "github.com/ops/media-sync",
      host: "atlas",
      version: "v1.4.2",
      nextVersion: "v1.5.0",
      health: "warning",
      lastActivity: "27m ago",
      tokenBriefSize: 71,
      summary: "Rsync delta pipeline ships cleanly on atlas. S3 cold-archive feature is 60% complete but blocked by a retry loop bug on partial multipart uploads."
    },
    {
      slug: "home-telemetry",
      name: "home-telemetry",
      repo: "github.com/ops/home-telemetry",
      host: "pi-edge",
      version: "v2.1.0",
      nextVersion: "v2.2.0",
      health: "blocked",
      lastActivity: "2h ago",
      tokenBriefSize: 64,
      summary: "MQTT ingestion runs steady at 40 msg/s. Timescale retention policy crashed on pi-edge due to disk pressure; alerting rewrite paused until cleanup lands."
    },
    {
      slug: "local-llm-proxy",
      name: "local-llm-proxy",
      repo: "github.com/ops/local-llm-proxy",
      host: "gpu-box",
      version: "v0.3.1",
      nextVersion: "v0.4.0",
      health: "active",
      lastActivity: "12m ago",
      tokenBriefSize: 52,
      summary: "OpenAI-compatible proxy routes Qwen-14B and DeepSeek requests over Tailscale. Queue fairness and streaming abort cleanup are active for v0.4.0."
    },
    {
      slug: "deploy-ctl",
      name: "deploy-ctl",
      repo: "github.com/ops/deploy-ctl",
      host: "falcon",
      version: "v0.9.3",
      nextVersion: "v1.0.0",
      health: "healthy",
      lastActivity: "1d ago",
      tokenBriefSize: 39,
      summary: "Zero-downtime systemd unit switcher shipped v0.9.3 cleanly. No open bugs. Ready to scope v1.0 rollback snapshots when time permits."
    }
  ],

  items: [
    // === issue-tracker ===
    {
      id: 101, project: "issue-tracker", type: "goal", status: "wip", priority: "p1", parentId: null,
      title: "v0.2.0 Distributed Agent MVP",
      body: "Single Rust binary deployed on falcon behind reverse proxy, reachable over Tailscale from every T3 Code host with sub-100-token CLI reads.",
      updatedAt: "4m ago", agent: "human",
      links: [],
      events: [
        { at: "2d ago", by: "human", text: "Goal created for v0.2.0 release" },
        { at: "4m ago", by: "local-qwen", text: "Summary refreshed: 3/7 child items done" }
      ]
    },
    {
      id: 102, project: "issue-tracker", type: "feature", status: "done", priority: "p1", parentId: 101,
      title: "SQLite WAL schema + Axum REST core",
      body: "Unified items table, item_links, events, and projects with static bearer auth middleware.",
      updatedAt: "5h ago", agent: "claude-sonnet",
      links: [],
      events: [
        { at: "6h ago", by: "claude-sonnet", text: "status -> wip" },
        { at: "5h ago", by: "claude-sonnet", text: "done: migrations + CRUD routes passing" }
      ]
    },
    {
      id: 103, project: "issue-tracker", type: "feature", status: "wip", priority: "p1", parentId: 101,
      title: "Token-minimal CLI (brief, ls, set, add, link)",
      body: "Single clap binary formatting terse plain-text responses and detecting project from git remote.",
      updatedAt: "4m ago", agent: "codex",
      links: [],
      events: [
        { at: "42m ago", by: "codex", text: "status -> wip" },
        { at: "4m ago", by: "codex", text: "brief and set implemented; investigating ssh remote parsing" }
      ]
    },
    {
      id: 104, project: "issue-tracker", type: "bug", status: "wip", priority: "p1", parentId: 103,
      title: "SSH git remote URL fails normalization on custom port",
      body: "Remotes formatted as ssh://git@github.com:22/ops/repo.git throw parse error instead of resolving to github.com/ops/repo.",
      updatedAt: "9m ago", agent: "codex",
      links: [{ to: 103, rel: "blocks" }],
      events: [
        { at: "15m ago", by: "codex", text: "opened bug linked to #103" },
        { at: "9m ago", by: "codex", text: "added failing unit test for scp + ssh:// variants" }
      ]
    },
    {
      id: 105, project: "issue-tracker", type: "task", status: "todo", priority: "p2", parentId: 101,
      title: "Debounced local AI project summary worker",
      body: "Spawn tokio task 30s after item close to call OpenAI-compatible endpoint and refresh projects.summary.",
      updatedAt: "3h ago", agent: "human",
      links: [{ to: 401, rel: "relates_to" }],
      events: [{ at: "3h ago", by: "human", text: "created task under v0.2.0" }]
    },
    {
      id: 106, project: "issue-tracker", type: "feature", status: "todo", priority: "p2", parentId: 101,
      title: "Read-only dashboard baked into Rust binary",
      body: "Pick winning prototype layout and render via askama templates with zero JS build step.",
      updatedAt: "1h ago", agent: "human",
      links: [],
      events: [{ at: "1h ago", by: "human", text: "reviewing 10 layout prototypes" }]
    },
    {
      id: 107, project: "issue-tracker", type: "goal", status: "idea", priority: "p3", parentId: null,
      title: "v0.3.0 Rough-Note AI Drafting & Git Hooks",
      body: "Paste messy notes or hook post-commit diffs so local AI proposes structured features and progress notes.",
      updatedAt: "1d ago", agent: "human",
      links: [],
      events: [{ at: "1d ago", by: "human", text: "captured future milestone" }]
    },
    {
      id: 108, project: "issue-tracker", type: "task", status: "done", priority: "p1", parentId: 102,
      title: "Bearer token auth middleware",
      body: "Validate Authorization header against TRACKER_TOKEN env var on all /api routes.",
      updatedAt: "5h ago", agent: "claude-sonnet",
      links: [],
      events: [{ at: "5h ago", by: "claude-sonnet", text: "done: constant-time compare + tests" }]
    },

    // === media-sync ===
    {
      id: 201, project: "media-sync", type: "goal", status: "wip", priority: "p1", parentId: null,
      title: "v1.5.0 Cold S3 Archival",
      body: "Automatically tier video shoots older than 90 days to S3 Glacier while keeping local thumbnails.",
      updatedAt: "27m ago", agent: "human",
      links: [],
      events: [{ at: "4d ago", by: "human", text: "goal scoped for v1.5.0" }]
    },
    {
      id: 202, project: "media-sync", type: "feature", status: "blocked", priority: "p1", parentId: 201,
      title: "Multipart chunk uploader with checksum resume",
      body: "Split >500MB files into 64MB chunks and persist ETags in local manifest.",
      updatedAt: "27m ago", agent: "claude-sonnet",
      links: [],
      events: [
        { at: "2h ago", by: "claude-sonnet", text: "uploaded 14GB test batch; hit retry loop on timeout" },
        { at: "27m ago", by: "claude-sonnet", text: "status -> blocked by #203" }
      ]
    },
    {
      id: 203, project: "media-sync", type: "bug", status: "todo", priority: "p1", parentId: 202,
      title: "Infinite retry loop when S3 returns 400 InvalidPart",
      body: "Backoff logic treats 400 client errors as transient network drops and hammers endpoint forever.",
      updatedAt: "27m ago", agent: "claude-sonnet",
      links: [{ to: 202, rel: "blocks" }],
      events: [{ at: "27m ago", by: "claude-sonnet", text: "reproduced on atlas with truncated part #7" }]
    },
    {
      id: 204, project: "media-sync", type: "feature", status: "done", priority: "p2", parentId: 201,
      title: "Local thumbnail retention index",
      body: "Keep 480p webp previews locally after cold archive move.",
      updatedAt: "1d ago", agent: "codex",
      links: [],
      events: [{ at: "1d ago", by: "codex", text: "done: 2,400 assets indexed in 1.8s" }]
    },
    {
      id: 205, project: "media-sync", type: "bug", status: "todo", priority: "p2", parentId: 204,
      title: "HEIC orientation EXIF ignored on vertical clips",
      body: "Thumbnails from iPhone vertical imports render rotated 90deg.",
      updatedAt: "6h ago", agent: "human",
      links: [{ to: 204, rel: "relates_to" }],
      events: [{ at: "6h ago", by: "human", text: "spotted in gallery view" }]
    },
    {
      id: 206, project: "media-sync", type: "task", status: "idea", priority: "p3", parentId: 201,
      title: "Bandwidth cap schedule during daytime hours",
      body: "Throttle upload to 4MB/s between 08:00 and 22:00.",
      updatedAt: "3d ago", agent: "human",
      links: [],
      events: []
    },

    // === home-telemetry ===
    {
      id: 301, project: "home-telemetry", type: "goal", status: "blocked", priority: "p1", parentId: null,
      title: "v2.2.0 Disk-Safe Retention & Alerting",
      body: "Prevent SD card fills on pi-edge and move Telegram alert rules to declarative YAML.",
      updatedAt: "2h ago", agent: "human",
      links: [],
      events: []
    },
    {
      id: 302, project: "home-telemetry", type: "bug", status: "wip", priority: "p1", parentId: 301,
      title: "Timescale chunk drop fails at 94% disk usage",
      body: "VACUUM requires free temp space that pi-edge no longer has; ingestion stalls for 40s every hour.",
      updatedAt: "2h ago", agent: "claude-sonnet",
      links: [{ to: 303, rel: "blocks" }],
      events: [
        { at: "3h ago", by: "human", text: "CRITICAL: pi-edge root partition at 94%" },
        { at: "2h ago", by: "claude-sonnet", text: "testing drop_chunks with cascade before compression" }
      ]
    },
    {
      id: 303, project: "home-telemetry", type: "feature", status: "blocked", priority: "p2", parentId: 301,
      title: "YAML alert rule engine for power spikes",
      body: "Trigger alert when inverter draw exceeds 3.8kW for >5m.",
      updatedAt: "5h ago", agent: "codex",
      links: [],
      events: [{ at: "5h ago", by: "codex", text: "paused while #302 disk pressure is resolved" }]
    },
    {
      id: 304, project: "home-telemetry", type: "task", status: "done", priority: "p2", parentId: 301,
      title: "Prometheus /metrics exporter for Zigbee bridge",
      body: "Expose link quality and battery % per sensor.",
      updatedAt: "2d ago", agent: "codex",
      links: [],
      events: [{ at: "2d ago", by: "codex", text: "done: 28 sensors reporting" }]
    },

    // === local-llm-proxy ===
    {
      id: 401, project: "local-llm-proxy", type: "goal", status: "wip", priority: "p1", parentId: null,
      title: "v0.4.0 Multi-Agent Fair Queue",
      body: "Keep interactive T3 Code chats snappy while background summarizers run on the same GPU.",
      updatedAt: "12m ago", agent: "human",
      links: [],
      events: []
    },
    {
      id: 402, project: "local-llm-proxy", type: "feature", status: "wip", priority: "p1", parentId: 401,
      title: "Priority lanes for interactive vs background calls",
      body: "Inspect X-Priority header and preempt queued background summarization prompts.",
      updatedAt: "12m ago", agent: "claude-sonnet",
      links: [],
      events: [{ at: "12m ago", by: "claude-sonnet", text: "queue scheduler passing load bench at 12 req/s" }]
    },
    {
      id: 403, project: "local-llm-proxy", type: "bug", status: "todo", priority: "p1", parentId: 402,
      title: "Cancelled SSE stream leaks GPU slot for 15 seconds",
      body: "When client drops mid-stream, upstream llama.cpp request is not aborted until read timeout.",
      updatedAt: "35m ago", agent: "claude-sonnet",
      links: [{ to: 402, rel: "blocks" }],
      events: [{ at: "35m ago", by: "claude-sonnet", text: "reproduced via curl abort" }]
    },
    {
      id: 404, project: "local-llm-proxy", type: "task", status: "done", priority: "p2", parentId: 401,
      title: "Per-client token counter in SQLite",
      body: "Track prompt and completion tokens per project caller.",
      updatedAt: "1d ago", agent: "codex",
      links: [],
      events: [{ at: "1d ago", by: "codex", text: "done: /stats endpoint live" }]
    },
    {
      id: 405, project: "local-llm-proxy", type: "feature", status: "idea", priority: "p3", parentId: 401,
      title: "Automatic fallback to small fast model on queue depth > 5",
      body: "Route low-priority jobs to 3B model when 14B queue saturates.",
      updatedAt: "2d ago", agent: "human",
      links: [],
      events: []
    },

    // === deploy-ctl ===
    {
      id: 501, project: "deploy-ctl", type: "goal", status: "idea", priority: "p3", parentId: null,
      title: "v1.0.0 Atomic Rollback Snapshots",
      body: "Keep last 3 compiled binaries and health-check before flipping systemd symlink.",
      updatedAt: "1d ago", agent: "human",
      links: [],
      events: []
    },
    {
      id: 502, project: "deploy-ctl", type: "feature", status: "done", priority: "p1", parentId: 501,
      title: "Tailscale SSH binary push + restart",
      body: "Copy release artifact and reload unit cleanly.",
      updatedAt: "1d ago", agent: "codex",
      links: [],
      events: [{ at: "1d ago", by: "codex", text: "done: released v0.9.3" }]
    },
    {
      id: 503, project: "deploy-ctl", type: "task", status: "todo", priority: "p3", parentId: 501,
      title: "Post-reload HTTP /healthz check with auto-revert",
      body: "Revert symlink if /healthz fails 3 consecutive probes.",
      updatedAt: "1d ago", agent: "human",
      links: [],
      events: []
    }
  ]
};

window.TRACKER_HELPERS = {
  byProject(slug) {
    return window.TRACKER_DATA.items.filter(i => i.project === slug);
  },
  byId(id) {
    return window.TRACKER_DATA.items.find(i => i.id === id);
  },
  childrenOf(id) {
    return window.TRACKER_DATA.items.filter(i => i.parentId === id);
  },
  descendantsOf(id) {
    const out = [];
    const walk = (pid) => {
      for (const c of window.TRACKER_DATA.items) {
        if (c.parentId === pid) { out.push(c); walk(c.id); }
      }
    };
    walk(id);
    return out;
  },
  linkedBugsFor(itemId) {
    return window.TRACKER_DATA.items.filter(i =>
      i.type === "bug" && (i.parentId === itemId || (i.links || []).some(l => l.to === itemId))
    );
  },
  blockersFor(itemId) {
    return window.TRACKER_DATA.items.filter(i =>
      (i.links || []).some(l => l.to === itemId && l.rel === "blocks") && i.status !== "done"
    );
  },
  goalProgress(goalId) {
    const kids = this.descendantsOf(goalId);
    if (!kids.length) return { done: 0, total: 0, pct: 0, wip: 0, blocked: 0, bugs: 0 };
    const done = kids.filter(k => k.status === "done").length;
    const wip = kids.filter(k => k.status === "wip").length;
    const blocked = kids.filter(k => k.status === "blocked").length;
    const bugs = kids.filter(k => k.type === "bug" && k.status !== "done").length;
    return { done, total: kids.length, pct: Math.round((done / kids.length) * 100), wip, blocked, bugs };
  },
  projectStats(slug) {
    const items = this.byProject(slug).filter(i => i.type !== "goal");
    const done = items.filter(i => i.status === "done").length;
    const wip = items.filter(i => i.status === "wip");
    const blocked = items.filter(i => i.status === "blocked");
    const openBugs = items.filter(i => i.type === "bug" && i.status !== "done");
    const missing = items.filter(i => i.status === "todo" || i.status === "idea");
    const pct = items.length ? Math.round((done / items.length) * 100) : 100;
    return { total: items.length, done, wip, blocked, openBugs, missing, pct };
  },
  allRecentEvents() {
    const evs = [];
    for (const item of window.TRACKER_DATA.items) {
      for (const e of (item.events || [])) {
        evs.push({ ...e, itemId: item.id, project: item.project, itemTitle: item.title, itemType: item.type, itemStatus: item.status });
      }
    }
    const order = (s) => {
      const m = s.match(/^(\d+)([mhd])/);
      if (!m) return 999999;
      const n = Number(m[1]);
      return m[2] === "m" ? n : m[2] === "h" ? n * 60 : n * 1440;
    };
    return evs.sort((a, b) => order(a.at) - order(b.at));
  },
  renderBrief(slug) {
    const p = window.TRACKER_DATA.projects.find(x => x.slug === slug);
    const items = this.byProject(slug);
    const wip = items.filter(i => i.status === "wip" && i.type !== "goal");
    const bugs = items.filter(i => i.type === "bug" && i.status !== "done");
    const next = items.filter(i => i.status === "todo" && i.type !== "bug");
    const lines = [
      `proj: ${p.slug} ${p.version} (next ${p.nextVersion})`,
      `summary: ${p.summary}`
    ];
    if (wip.length) {
      lines.push("wip:");
      wip.forEach(i => lines.push(`  #${i.id} [${i.type}] ${i.title}`));
    }
    if (bugs.length) {
      lines.push("bugs:");
      bugs.forEach(i => {
        const tgt = i.parentId ? ` -> #${i.parentId}` : "";
        lines.push(`  #${i.id} [${i.priority}] ${i.title}${tgt}`);
      });
    }
    if (next.length) {
      lines.push("next:");
      next.slice(0, 3).forEach(i => lines.push(`  #${i.id} [${i.type}] ${i.title}`));
    }
    return lines.join("\n");
  }
};
