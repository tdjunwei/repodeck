<script lang="ts">
  import { t } from "./i18n/index.svelte";
  // Coding agents (Claude Code, Codex) at work in this repo's worktrees: what each
  // session is doing, and starting or resuming one in the terminal.
  import { api, errorText, relativeTime, type AgentSession, type Worktree } from "./api";
  import { app } from "./store.svelte";
  import { ui } from "./ui.svelte";
  import Icon from "./Icon.svelte";
  import type { MenuItem } from "./ContextMenu.svelte";

  let {
    path,
    filter = "",
    onmenu,
  }: {
    path: string;
    filter?: string;
    onmenu: (e: MouseEvent, items: MenuItem[]) => void;
  } = $props();

  const TOOLS = [
    { id: "claude", name: "Claude Code", short: "CC" },
    { id: "codex", name: "Codex", short: "CX" },
  ] as const;
  type ToolId = (typeof TOOLS)[number]["id"];
  const toolName = (t: string) => TOOLS.find((x) => x.id === t)?.name ?? t;

  let trees = $state<Worktree[]>([]);
  let sessions = $state<AgentSession[]>([]);
  let installed = $state<string[] | null>(null);
  let loaded = $state(false);
  const closed = $derived(ui.isCollapsed("agents") && !filter.trim());

  api.agentTools().then((list) => (installed = list), () => (installed = []));

  const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);
  async function load(p: string) {
    const t = await api.worktreeList(p).catch(() => [] as Worktree[]);
    const roots = t.length ? t.map((w) => w.path) : [p];
    const s = await api.agentSessions(roots).catch(() => [] as AgentSession[]);
    if (p !== path) return;
    if (!same(t, trees)) trees = t;
    if (!same(s, sessions)) sessions = s;
    loaded = true;
  }

  // sessions change on their own: look again every few seconds while open and visible
  let shownFor = "";
  $effect(() => {
    const p = path;
    void app.version;
    if (p !== shownFor) {
      shownFor = p;
      loaded = false;
      sessions = [];
    }
    load(p);
    if (closed) return;
    const t = setInterval(() => document.visibilityState === "visible" && load(p), 3000);
    return () => clearInterval(t);
  });

  /** The worktree a session works in (the deepest one holding its folder). */
  function treeOf(s: AgentSession): string {
    const c = s.cwd.replace(/\/$/, "");
    let best = path;
    for (const t of trees) {
      const r = t.path.replace(/\/$/, "");
      if ((c === r || c.startsWith(r + "/")) && r.length >= best.length) best = t.path;
    }
    return best;
  }

  const q = $derived(filter.trim().toLowerCase());
  const groups = $derived.by(() => {
    const list = trees.length ? trees : [{ path, branch: null, head: "", main: true } as unknown as Worktree];
    return list
      .map((t) => ({
        tree: t,
        sessions: sessions.filter((s) => treeOf(s) === t.path && (!q || `${s.title} ${toolName(s.tool)}`.toLowerCase().includes(q))),
      }))
      .filter((g) => !q || g.sessions.length);
  });
  const active = $derived(sessions.filter((s) => s.running).length);

  const STATE = $derived({
    working: { label: t("agents.working"), cls: "work" },
    approval: { label: t("agents.approval"), cls: "ask" },
    waiting: { label: t("agents.waiting"), cls: "turn" },
    ended: { label: t("agents.ended"), cls: "done" },
  });

  async function start(dir: string, tool: ToolId, resume: string | null = null) {
    try {
      await api.agentStart(dir, tool, resume);
      app.toast("success", t(resume ? "agents.resuming" : "agents.starting", { tool: toolName(tool) }));
      setTimeout(() => load(path), 2500);
    } catch (e) {
      app.toast("error", errorText(e));
    }
  }

  function startMenu(e: MouseEvent, dir: string) {
    e.preventDefault();
    e.stopPropagation();
    onmenu(e, [
      { header: t("agents.startIn", { folder: dir.split("/").pop() ?? dir }) },
      ...TOOLS.map((tool) => ({
        label: tool.name,
        disabled: !!installed && !installed.includes(tool.id),
        hint: installed && !installed.includes(tool.id) ? t("common.notInstalled") : t("agents.opensTerminal"),
        run: () => start(dir, tool.id),
      })),
    ]);
  }

  function sessionMenu(e: MouseEvent, s: AgentSession) {
    e.preventDefault();
    const items: MenuItem[] = [{ header: s.title || toolName(s.tool) }];
    if (!s.running) items.push({ label: t("agents.resume"), run: () => start(s.cwd, s.tool, s.id) });
    else items.push({ label: t("agents.inTerminal"), disabled: true });
    items.push(
      { label: t("agents.openFolder"), run: () => api.openIn("terminal", s.cwd) },
      { label: t("agents.copyId"), run: () => navigator.clipboard.writeText(s.id) },
    );
    if (treeOf(s) !== path) items.push({ separator: true }, { label: t("agents.openTree"), run: () => app.addRepo(treeOf(s)) });
    onmenu(e, items);
  }
</script>

<div class="head" class:open-head={!closed}>
  <button class="section" onclick={() => ui.toggle("agents")}>
    <span class="caret" class:open={!closed}><Icon name="chevron" size={13} /></span>
    <Icon name="agent" size={13} />
    <span class="sname">{t("agents.title")}</span>
    {#if active}<span class="live" title={t("agents.runningTip")}>{active}</span>{/if}
    <span class="count">{loaded ? sessions.length : ""}</span>
  </button>
  <button class="mini new" title={t("agents.startTip")} onclick={(e) => startMenu(e, path)}>＋</button>
</div>
{#if !closed}
  <div class="sec-body">
    {#each groups as g (g.tree.path)}
      <div class="tree">
        <span class="tname" title={g.tree.path}
          ><Icon name="branch" size={12} /> {g.tree.branch ?? (g.tree.head ? t("common.detachedAt", { sha: g.tree.head.slice(0, 7) }) : (g.tree.path.split("/").pop() ?? ""))}</span
        >
        {#if trees.length > 1}<span class="tdir">{g.tree.path.split("/").pop()}</span>{/if}
        <button class="start" onclick={(e) => startMenu(e, g.tree.path)} title={t("agents.startTreeTip")}>{t("agents.start")}</button>
      </div>
      {#each g.sessions as s (s.tool + s.id)}
        {@const st = STATE[s.state]}
        <button
          class="sess"
          onclick={(e) => sessionMenu(e, s)}
          oncontextmenu={(e) => sessionMenu(e, s)}
          title={`${toolName(s.tool)} · ${st.label}\n${s.title}\n${s.cwd}`}
        >
          <span class="tool {s.tool}">{TOOLS.find((t) => t.id === s.tool)?.short}</span>
          <span class="t">
            <span class="title">{s.title || t("agents.noPrompt")}</span>
            <span class="sub"><span class="dot {st.cls}"></span>{st.label} · {relativeTime(s.updated)}</span>
          </span>
        </button>
      {:else}
        <div class="note">{loaded ? t("agents.empty") : t("agents.looking")}</div>
      {/each}
    {:else}
      <div class="note">{t("agents.noMatch", { text: filter.trim() })}</div>
    {/each}
  </div>
{/if}

<style>
  .head {
    display: flex;
    align-items: center;
  }
  .section {
    all: unset;
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 9px 6px 5px 12px; /* a button follows */
    color: var(--muted);
    cursor: pointer;
    font-size: 11px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.05em;
  }
  .section:hover {
    color: var(--fg);
  }
  .caret {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 14px;
    flex: 0 0 14px;
    transition: transform 0.12s ease;
  }
  .caret.open {
    transform: rotate(90deg);
  }
  .sname {
    flex: 1;
    min-width: 0;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .count {
    font-size: 11px;
    font-weight: 400;
    background: var(--hover);
    border-radius: 8px;
    padding: 0 7px;
  }
  .live {
    font-size: 10.5px;
    font-weight: 600;
    color: var(--on-good);
    background: var(--fill-good);
    border-radius: 8px;
    padding: 0 6px;
  }
  .new {
    padding: 0 7px;
    margin: 4px 8px 0 0;
    font-size: 12px;
  }
  .open-head .section {
    color: var(--fg);
  }
  .open-head {
    position: sticky;
    top: 0;
    z-index: 2;
    background: var(--panel);
  }
  .sec-body {
    margin: 0 6px 8px 17px;
    border-left: 1px solid color-mix(in srgb, var(--accent) 25%, var(--line));
  }
  .tree {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 6px 8px 2px 10px;
    font-size: 12px;
    min-width: 0;
  }
  .tname {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-weight: 600;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .tdir {
    color: var(--muted);
    font-size: 11px;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .start {
    margin-left: auto;
    flex: 0 0 auto;
    padding: 1px 8px;
    font-size: 11px;
  }
  .sess {
    all: unset;
    box-sizing: border-box;
    width: 100%;
    display: flex;
    gap: 8px;
    align-items: center;
    padding: 5px 10px;
    cursor: pointer;
    border-radius: 6px;
  }
  .sess:hover {
    background: var(--hover);
  }
  .tool {
    flex: 0 0 auto;
    width: 22px;
    height: 18px;
    border-radius: 5px;
    font-size: 9.5px;
    font-weight: 700;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    color: #fff;
  }
  .tool.claude {
    background: #b5532f;
  }
  .tool.codex {
    background: #4b5563;
  }
  .t {
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .title,
  .sub {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .title {
    font-size: 12.5px;
  }
  .sub {
    font-size: 11px;
    color: var(--muted);
    display: flex;
    align-items: center;
    gap: 5px;
  }
  .dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    flex: 0 0 auto;
    background: var(--muted);
  }
  .dot.work {
    background: #4c9aff;
    animation: pulse 1.2s ease-in-out infinite;
  }
  .dot.ask {
    background: #f5a623;
  }
  .dot.turn {
    background: #36b37e;
  }
  @keyframes pulse {
    50% {
      opacity: 0.35;
    }
  }
  .note {
    font-size: 11.5px;
    color: var(--muted);
    padding: 4px 12px 6px 10px;
    line-height: 1.4;
  }
</style>
