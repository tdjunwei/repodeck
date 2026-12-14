<script lang="ts">
  // Stashes and worktrees of the repo, in the branch panel.
  import { ask } from "@tauri-apps/plugin-dialog";
  import { api, errorText, relativeTime, type Stash, type Worktree } from "./api";
  import { app } from "./store.svelte";
  import { ui } from "./ui.svelte";
  import Icon from "./Icon.svelte";
  import type { MenuItem } from "./ContextMenu.svelte";
  import { stashAction as runStash } from "./stashActions";

  let {
    path,
    filter = "",
    onmenu,
    onnewworktree,
    selected = null,
    onselect,
  }: {
    path: string;
    filter?: string;
    /** sha of the stash shown in the detail pane */
    selected?: string | null;
    onselect: (s: Stash) => void;
    onmenu: (e: MouseEvent, items: MenuItem[]) => void;
    onnewworktree: () => void;
  } = $props();

  let stashes = $state<Stash[]>([]);
  let trees = $state<Worktree[]>([]);
  const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);

  $effect(() => {
    const p = path;
    void app.version;
    api.stashList(p).catch(() => [] as Stash[]).then((s) => p === path && !same(s, stashes) && (stashes = s));
    api.worktreeList(p).catch(() => [] as Worktree[]).then((w) => p === path && !same(w, trees) && (trees = w));
  });

  const q = $derived(filter.trim().toLowerCase());
  const shownStashes = $derived(q ? stashes.filter((s) => s.message.toLowerCase().includes(q)) : stashes);
  const shownTrees = $derived(
    q ? trees.filter((t) => `${t.branch ?? ""} ${t.path}`.toLowerCase().includes(q)) : trees,
  );
  const stashClosed = $derived(ui.isCollapsed("stashes") && !q);
  const treeClosed = $derived(ui.isCollapsed("worktrees") && !q);

  const stashAction = (s: Stash, kind: "apply" | "pop" | "drop") => runStash(path, s, kind);

  function stashMenu(e: MouseEvent, s: Stash) {
    e.preventDefault();
    onmenu(e, [
      { header: s.message },
      { label: "Show changes", run: () => onselect(s) },
      { label: "Pop (apply and delete)", run: () => stashAction(s, "pop") },
      { label: "Apply (keep the stash)", run: () => stashAction(s, "apply") },
      { separator: true },
      { label: "Delete stash", danger: true, run: () => stashAction(s, "drop") },
    ]);
  }

  async function openTree(t: Worktree) {
    await app.addRepo(t.path);
  }

  async function removeTree(t: Worktree) {
    if (!(await ask(`Remove the worktree at ${t.path}? The branch ${t.branch ?? ""} stays.`, { title: "RepoDeck", kind: "warning" })))
      return;
    try {
      await api.worktreeRemove(path, t.path, false);
    } catch (e) {
      const force = await ask(
        `${errorText(e)}\n\nRemove it anyway? Its uncommitted changes are lost; this can't be undone.`,
        { title: "RepoDeck", kind: "warning", okLabel: "Remove anyway" },
      );
      if (!force) return;
      try {
        await api.worktreeRemove(path, t.path, true);
      } catch (e2) {
        app.toast("error", errorText(e2));
        return;
      }
    }
    app.forgetRepo?.(t.path);
    app.toast("success", "Worktree removed");
    app.version++;
  }

  function treeMenu(e: MouseEvent, t: Worktree) {
    e.preventDefault();
    const items: MenuItem[] = [
      { header: t.path },
      { label: "Open in RepoDeck", run: () => openTree(t) },
      { label: "Open in VS Code", run: () => api.openIn("vscode", t.path) },
      { label: "Open in Terminal", run: () => api.openIn("terminal", t.path) },
    ];
    if (!t.main) items.push({ separator: true }, { label: "Remove worktree…", danger: true, run: () => removeTree(t) });
    onmenu(e, items);
  }
</script>

<button class="section" class:open-head={!treeClosed} onclick={() => ui.toggle("worktrees")}>
  <span class="caret" class:open={!treeClosed}><Icon name="chevron" size={13} /></span>
  <Icon name="folder" size={13} />
  <span class="sname">Worktrees</span>
  <span class="count">{q ? `${shownTrees.length}/${trees.length}` : trees.length}</span>
</button>
{#if !treeClosed}
  <div class="sec-body">
  {#if q && trees.length && !shownTrees.length}<div class="note">None match “{filter.trim()}”.</div>{/if}
  {#each shownTrees as t (t.path)}
    <button
      class="row"
      class:here={t.path === path}
      onclick={() => openTree(t)}
      oncontextmenu={(e) => treeMenu(e, t)}
      title={`${t.path}\nClick to open · right-click for more`}
    >
      <span class="name">{t.branch ?? `detached ${t.head.slice(0, 7)}`}{t.main ? " (main)" : ""}</span>
      <span class="sub">{t.path.split("/").pop()}{t.locked ? " · locked" : ""}{t.prunable ? " · missing" : ""}</span>
    </button>
  {/each}
  <button class="add" onclick={onnewworktree}>＋ New worktree…</button>
  </div>
{/if}

<button class="section" class:open-head={!stashClosed} onclick={() => ui.toggle("stashes")}>
  <span class="caret" class:open={!stashClosed}><Icon name="chevron" size={13} /></span>
  <Icon name="stash" size={13} />
  <span class="sname">Stashes</span>
  <span class="count">{q ? `${shownStashes.length}/${stashes.length}` : stashes.length}</span>
</button>
{#if !stashClosed}
  <div class="sec-body">
  {#each shownStashes as s (s.name)}
    <button
      class="row"
      class:sel={selected === s.sha}
      onclick={() => onselect(s)}
      oncontextmenu={(e) => stashMenu(e, s)}
      title={`${s.message}\nClick to see its changes · right-click for pop / apply / delete`}
    >
      <span class="name">{s.message}</span>
      <span class="sub">{s.name} · {relativeTime(s.time)}</span>
    </button>
  {:else}
    <div class="note">{q && stashes.length ? `None match “${filter.trim()}”.` : "No stashes."}</div>
  {/each}
  </div>
{/if}

<style>
  .section {
    all: unset;
    box-sizing: border-box;
    display: flex;
    align-items: center;
    gap: 6px;
    width: 100%;
    padding: 9px 12px 5px;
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
  .row {
    all: unset;
    box-sizing: border-box;
    width: 100%;
    display: flex;
    flex-direction: column;
    padding: 4px 10px 4px 10px;
    border-radius: 6px;
    cursor: pointer;
  }
  .row.sel {
    background: color-mix(in srgb, var(--accent) 22%, transparent);
  }
  .row:hover {
    background: var(--hover);
  }
  .row.here .name {
    color: var(--accent);
    font-weight: 600;
  }
  .name,
  .sub {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .name {
    font-size: 12.5px;
  }
  .sub {
    font-size: 11px;
    color: var(--muted);
  }
  .add {
    all: unset;
    cursor: pointer;
    font-size: 12px;
    color: var(--accent);
    padding: 4px 10px 6px 10px;
  }
  .note {
    font-size: 11.5px;
    color: var(--muted);
    padding: 4px 12px 6px 10px;
  }
  /* open sections: header on top while scrolling, contents on a guide line */
  .open-head {
    color: var(--fg);
    position: sticky;
    top: 0;
    z-index: 2;
    background: var(--panel);
  }
  .sec-body {
    margin: 0 6px 8px 17px;
    border-left: 1px solid color-mix(in srgb, var(--accent) 25%, var(--line));
  }
</style>
