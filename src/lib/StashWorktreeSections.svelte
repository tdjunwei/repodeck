<script lang="ts">
  import { t } from "./i18n/index.svelte";
  import { ask } from "./dialog.svelte";
  // Stashes and worktrees of the repo, in the branch panel.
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
      { label: t("stash.show"), run: () => onselect(s) },
      { label: t("stash.popMenu"), run: () => stashAction(s, "pop") },
      { label: t("stash.applyMenu"), run: () => stashAction(s, "apply") },
      { separator: true },
      { label: t("stash.deleteMenu"), danger: true, run: () => stashAction(s, "drop") },
    ]);
  }

  async function openTree(w: Worktree) {
    await app.addRepo(w.path);
  }

  async function removeTree(w: Worktree) {
    const question = w.branch ? t("tree.askRemove", { path: w.path, branch: w.branch }) : t("tree.askRemoveDetached", { path: w.path });
    if (!(await ask(question, { kind: "warning" }))) return;
    try {
      await api.worktreeRemove(path, w.path, false);
    } catch (e) {
      const force = await ask(t("tree.askForce", { error: errorText(e) }), { kind: "warning", okLabel: t("tree.removeAnyway") });
      if (!force) return;
      try {
        await api.worktreeRemove(path, w.path, true);
      } catch (e2) {
        app.toast("error", errorText(e2));
        return;
      }
    }
    app.forgetRepo?.(w.path);
    app.toast("success", t("tree.removed"));
    app.version++;
  }

  function treeMenu(e: MouseEvent, w: Worktree) {
    e.preventDefault();
    const items: MenuItem[] = [
      { header: w.path },
      { label: t("tree.open"), run: () => openTree(w) },
      { label: t("common.openVscode"), run: () => api.openIn("vscode", w.path) },
      { label: t("common.openTerminal"), run: () => api.openIn("terminal", w.path) },
    ];
    if (!w.main) items.push({ separator: true }, { label: t("tree.removeMenu"), danger: true, run: () => removeTree(w) });
    onmenu(e, items);
  }
</script>

<button class="section" class:open-head={!treeClosed} onclick={() => ui.toggle("worktrees")}>
  <span class="caret" class:open={!treeClosed}><Icon name="chevron" size={13} /></span>
  <Icon name="folder" size={13} />
  <span class="sname">{t("tree.title")}</span>
  <span class="count">{q ? `${shownTrees.length}/${trees.length}` : trees.length}</span>
</button>
{#if !treeClosed}
  <div class="sec-body">
  {#if q && trees.length && !shownTrees.length}<div class="note">{t("common.noneMatch", { text: filter.trim() })}</div>{/if}
  {#each shownTrees as w (w.path)}
    <button
      class="row"
      class:here={w.path === path}
      onclick={() => openTree(w)}
      oncontextmenu={(e) => treeMenu(e, w)}
      title={`${w.path}\n${t("tree.tip")}`}
    >
      <span class="name">{w.branch ?? t("common.detachedAt", { sha: w.head.slice(0, 7) })}{w.main ? ` ${t("tree.main")}` : ""}</span>
      <span class="sub">{w.path.split("/").pop()}{w.locked ? ` · ${t("tree.locked")}` : ""}{w.prunable ? ` · ${t("tree.missing")}` : ""}</span>
    </button>
  {/each}
  <button class="add" onclick={onnewworktree}>＋ {t("tree.new")}</button>
  </div>
{/if}

<button class="section" class:open-head={!stashClosed} onclick={() => ui.toggle("stashes")}>
  <span class="caret" class:open={!stashClosed}><Icon name="chevron" size={13} /></span>
  <Icon name="stash" size={13} />
  <span class="sname">{t("stash.title")}</span>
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
      title={`${s.message}\n${t("stash.tip")}`}
    >
      <span class="name">{s.message}</span>
      <span class="sub">{s.name} · {relativeTime(s.time)}</span>
    </button>
  {:else}
    <div class="note">{q && stashes.length ? t("common.noneMatch", { text: filter.trim() }) : t("stash.none")}</div>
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
