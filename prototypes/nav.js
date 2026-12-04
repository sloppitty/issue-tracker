// Floating prototype switcher bar so the user can flip between all 10 layouts
(function () {
  const PROTOTYPES = [
    { id: "01", file: "01-mission-grid.html", name: "01 Tactical Wallboard" },
    { id: "02", file: "02-editorial-digest.html", name: "02 Morning Briefing" },
    { id: "03", file: "03-terminal-tui.html", name: "03 Terminal TUI" },
    { id: "04", file: "04-linear-workbench.html", name: "04 Issue Workbench" },
    { id: "05", file: "05-roadmap-gantt.html", name: "05 Roadmap Spine" },
    { id: "06", file: "06-bug-triage-radar.html", name: "06 Blocker Radar" },
    { id: "07", file: "07-kanban-flow.html", name: "07 Swimlane Kanban" },
    { id: "08", file: "08-spatial-graph.html", name: "08 Dependency Graph" },
    { id: "09", file: "09-spreadsheet-ledger.html", name: "09 Dense Ledger" },
    { id: "10", file: "10-split-inbox-ai.html", name: "10 AI Studio" },
    { id: "10v2", file: "10-studio-v2.html", name: "10v2 Steering Studio" }
  ];

  const currentFile = location.pathname.split("/").pop() || "index.html";
  const idx = PROTOTYPES.findIndex(p => p.file === currentFile);
  if (idx === -1) return;

  const prev = PROTOTYPES[(idx - 1 + PROTOTYPES.length) % PROTOTYPES.length];
  const next = PROTOTYPES[(idx + 1) % PROTOTYPES.length];

  const bar = document.createElement("div");
  bar.id = "proto-switcher";
  bar.innerHTML = `
    <style>
      #proto-switcher {
        position: fixed;
        bottom: 14px;
        right: 14px;
        z-index: 99999;
        display: flex;
        align-items: center;
        gap: 6px;
        padding: 6px 10px;
        border-radius: 999px;
        background: rgba(15, 17, 21, 0.92);
        color: #f3f4f6;
        border: 1px solid rgba(255,255,255,0.16);
        box-shadow: 0 8px 28px rgba(0,0,0,0.35);
        font: 12px/1 ui-monospace, SFMono-Regular, Menlo, monospace;
        backdrop-filter: blur(8px);
      }
      #proto-switcher a, #proto-switcher select {
        color: #f3f4f6;
        text-decoration: none;
        background: transparent;
        border: none;
        font: inherit;
        cursor: pointer;
      }
      #proto-switcher a:hover { color: #60a5fa; }
      #proto-switcher select {
        background: rgba(255,255,255,0.08);
        padding: 4px 8px;
        border-radius: 6px;
        outline: none;
      }
      #proto-switcher select option { background: #111318; color: #f3f4f6; }
      #proto-switcher .sep { opacity: 0.35; }
    </style>
    <a href="index.html" title="All 10 Prototypes">All 10</a>
    <span class="sep">|</span>
    <a href="${prev.file}" title="Previous (${prev.name})">&larr;</a>
    <select aria-label="Switch prototype">
      ${PROTOTYPES.map(p => `<option value="${p.file}" ${p.file === currentFile ? "selected" : ""}>${p.name}</option>`).join("")}
    </select>
    <a href="${next.file}" title="Next (${next.name})">&rarr;</a>
  `;
  document.addEventListener("DOMContentLoaded", () => {
    document.body.appendChild(bar);
    bar.querySelector("select").addEventListener("change", (e) => {
      location.href = e.target.value;
    });
    document.addEventListener("keydown", (e) => {
      if (e.altKey && e.key === "ArrowLeft") location.href = prev.file;
      if (e.altKey && e.key === "ArrowRight") location.href = next.file;
    });
  });
})();
