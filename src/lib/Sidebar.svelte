<script lang="ts">
  import { app } from "./store.svelte";
  import { ui } from "./ui.svelte";
  import type { RepoStatus } from "./api";

  let { onsettings }: { onsettings: () => void } = $props();

  let query = $state("");
  let onlyChanged = $state(false);
  /** "" = all profiles, otherwise a profile id */
  let profileFilter = $state("");

  function groupOf(path: string): string {
    const root = app.settings?.roots.find((r) => path.startsWith(r + "/"));
    const rel = root ? path.slice(root.length + 1) : path;
    const parts = rel.split("/");
    return parts.length > 1 ? parts.slice(0, -1).join("/") : "·";
  }

  function needsAttention(s: RepoStatus | undefined): boolean {
    if (!s) return false;
    return (
      s.staged + s.unstaged + s.untracked + s.conflicted > 0 ||
      s.branch.ahead > 0 ||
      s.branch.behind > 0 ||
      !!s.operation ||
      !!s.error
    );
  }

  const groups = $derived.by(() => {
    const q = query.trim().toLowerCase();
    const pinned = app.settings?.pinned ?? [];
    const visible = app.repoPaths.filter((p) => {
      if (q && !p.toLowerCase().includes(q)) return false;
      if (onlyChanged && !needsAttention(app.statuses[p])) return false;
      if (profileFilter && app.profileOf(p)?.id !== profileFilter) return false;
      return true;
    });
    const map = new Map<string, string[]>();
    const pins = visible.filter((p) => pinned.includes(p));
    if (pins.length) map.set("★ Pinned", pins);
    for (const p of visible) {
      if (pins.includes(p)) continue;
      const g = groupOf(p);
      if (!map.has(g)) map.set(g, []);
      map.get(g)!.push(p);
    }
    return [...map.entries()];
  });

  const totals = $derived.by(() => {
    let dirty = 0,
      behind = 0,
      ahead = 0;
    for (const s of Object.values(app.statuses)) {
      if (s.staged + s.unstaged + s.untracked + s.conflicted > 0) dirty++;
      if (s.branch.behind > 0) behind++;
      if (s.branch.ahead > 0) ahead++;
    }
    return { dirty, behind, ahead };
  });

  const groupKey = (g: string) => "repo-group:" + g;
  const allKeys = $derived(groups.map(([g]) => groupKey(g)));
</script>

<aside class="sidebar" style="width:{ui.layout.sidebarW}px">
  <div class="top">
    <input class="search" placeholder="Filter repos…" bind:value={query} />
    <div class="row">
      <button onclick={() => app.refreshAll()} disabled={app.refreshing} title="Refresh status (⌘R)">
        {app.refreshing ? "…" : "↻"} Refresh
      </button>
      <button onclick={() => app.fetchAll()} title="git fetch --all in every repo">⇣ Fetch all</button>
      <button class="icon" onclick={onsettings} title="Settings">⚙</button>
    </div>
    <div class="filters">
      <label class="toggle">
        <input type="checkbox" bind:checked={onlyChanged} />
        Only with changes
      </label>
      <select bind:value={profileFilter} title="Show repos of one profile">
        <option value="">All profiles</option>
        {#each app.profiles as pr (pr.id)}
          <option value={pr.id}>{pr.label}</option>
        {/each}
      </select>
    </div>
    <div class="summary">
      <span class="muted">{totals.dirty} dirty · {totals.behind} behind · {totals.ahead} ahead</span>
      <span class="spacer"></span>
      <button class="mini" onclick={() => ui.setAll(allKeys, false)} title="Expand all groups">Expand all</button>
      <button class="mini" onclick={() => ui.setAll(allKeys, true)} title="Collapse all groups">Collapse all</button>
    </div>
  </div>

  <div class="list">
    {#if app.scanning}
      <div class="empty">Scanning…</div>
    {:else if !groups.length}
      <div class="empty">No repos found.</div>
    {/if}
    {#each groups as [group, paths] (group)}
      {@const closed = ui.isCollapsed(groupKey(group))}
      <button class="group" onclick={() => ui.toggle(groupKey(group))}>
        <span class="caret">{closed ? "▸" : "▾"}</span>
        <span class="gname">{group === "·" ? "(top level)" : group}</span>
        <span class="count">{paths.length}</span>
      </button>
      {#if !closed}
        {#each paths as p (p)}
          {@const s = app.statuses[p]}
          {@const changes = s ? s.staged + s.unstaged + s.untracked : 0}
          {@const prof = app.profileOf(p)}
          <div
            class="repo"
            class:active={app.selected === p}
            role="button"
            tabindex="0"
            onclick={() => app.select(p)}
            onkeydown={(e) => e.key === "Enter" && app.select(p)}
            title={p}
          >
            <div class="name">
              {s?.name ?? p.split("/").pop()}
              {#if prof && !prof.isDefault}
                <span class="prof" title={`Commits as ${prof.userName ?? ""} <${prof.userEmail ?? ""}> (${prof.displayPath})`}>{prof.label}</span>
              {/if}
              {#if app.busy[p]}<span class="spin" title={app.busy[p]}>◌</span>{/if}
            </div>
            <div class="meta">
              {#if s?.error}
                <span class="bad">error</span>
              {:else if s}
                <span class="branch">{s.branch.head ?? "detached"}</span>
                {#if s.operation}<span class="bad">{s.operation}!</span>{/if}
                {#if s.conflicted}<span class="bad">⚠{s.conflicted}</span>{/if}
                {#if changes}<span class="dirty">●{changes}</span>{/if}
                {#if s.branch.ahead}<span class="ahead">↑{s.branch.ahead}</span>{/if}
                {#if s.branch.behind}<span class="behind">↓{s.branch.behind}</span>{/if}
                {#if !s.branch.upstream && s.branch.head}<span class="muted" title="no upstream">⌀</span>{/if}
              {/if}
            </div>
            <button
              class="pin"
              class:on={app.settings?.pinned.includes(p)}
              title="Pin to top"
              onclick={(e) => {
                e.stopPropagation();
                app.togglePin(p);
              }}>★</button
            >
          </div>
        {/each}
      {/if}
    {/each}
  </div>
</aside>

<style>
  .sidebar {
    flex: 0 1 auto;
    min-width: 200px;
    display: flex;
    flex-direction: column;
    background: var(--panel);
  }
  .top {
    padding: 10px;
    display: flex;
    flex-direction: column;
    gap: 8px;
    border-bottom: 1px solid var(--line);
  }
  .search {
    width: 100%;
  }
  .row {
    display: flex;
    gap: 6px;
  }
  .row button {
    flex: 1;
  }
  .row .icon {
    flex: 0 0 32px;
  }
  .summary {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
  }
  .spacer {
    flex: 1;
  }
  .mini {
    padding: 2px 8px;
    font-size: 11px;
  }
  .filters {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .filters select {
    margin-left: auto;
    max-width: 130px;
    font: inherit;
    font-size: 12px;
    color: inherit;
    background: var(--bg);
    border: 1px solid var(--line);
    border-radius: 6px;
    padding: 3px 6px;
  }
  .prof {
    margin-left: 6px;
    font-size: 10.5px;
    font-weight: 500;
    padding: 1px 6px;
    border-radius: 8px;
    color: var(--accent);
    border: 1px solid color-mix(in srgb, var(--accent) 45%, transparent);
    vertical-align: 1px;
  }
  .toggle {
    font-size: 12px;
    display: flex;
    gap: 6px;
    align-items: center;
    flex-wrap: wrap;
  }
  .list {
    overflow-y: auto;
    flex: 1;
    padding-bottom: 20px;
  }
  .empty {
    padding: 16px;
    color: var(--muted);
  }
  .group {
    all: unset;
    display: flex;
    gap: 6px;
    align-items: center;
    width: calc(100% - 24px);
    padding: 10px 12px 6px;
    font-size: 11px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    color: var(--muted);
    cursor: pointer;
  }
  .group:hover {
    color: var(--fg);
  }
  .caret {
    width: 10px;
  }
  .gname {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .count {
    font-weight: 400;
    background: var(--hover);
    border-radius: 8px;
    padding: 0 7px;
  }
  .repo {
    position: relative;
    padding: 7px 30px 7px 22px;
    cursor: pointer;
    border-left: 3px solid transparent;
  }
  .repo:hover {
    background: var(--hover);
  }
  .repo.active {
    background: var(--selected);
    border-left-color: var(--accent);
  }
  .name {
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .meta {
    display: flex;
    gap: 6px;
    font-size: 12px;
    margin-top: 2px;
    white-space: nowrap;
    overflow: hidden;
  }
  .branch {
    color: var(--muted);
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .dirty {
    color: var(--warn);
  }
  .ahead {
    color: var(--good);
  }
  .behind {
    color: var(--info);
  }
  .bad {
    color: var(--bad);
  }
  .muted {
    color: var(--muted);
  }
  .pin {
    all: unset;
    position: absolute;
    right: 8px;
    top: 8px;
    cursor: pointer;
    color: transparent;
    font-size: 13px;
  }
  .repo:hover .pin {
    color: var(--muted);
  }
  .pin.on {
    color: var(--warn) !important;
  }
  .spin {
    display: inline-block;
    animation: spin 1s linear infinite;
    color: var(--accent);
    margin-left: 4px;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
</style>
