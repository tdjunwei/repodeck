<script lang="ts">
  // Open pull requests of the repo, in the branch panel.
  import { api, errorText, type PullSummary } from "./api";
  import Avatar from "./Avatar.svelte";
  import { ui } from "./ui.svelte";

  let {
    path,
    selected,
    filter = "",
    reload = 0,
    onselect,
    oncreate,
  }: {
    path: string;
    selected: number | null;
    filter?: string;
    reload?: number;
    onselect: (pr: PullSummary) => void;
    oncreate: () => void;
  } = $props();

  let list = $state<PullSummary[]>([]);
  let error = $state<string | null>(null);
  let loading = $state(false);

  async function load(p: string) {
    loading = true;
    error = null;
    try {
      const got = await api.prList(p);
      if (p === path) list = got;
    } catch (e) {
      if (p === path) {
        list = [];
        error = errorText(e);
      }
    } finally {
      loading = false;
    }
  }

  $effect(() => {
    void reload;
    load(path);
  });

  const shown = $derived.by(() => {
    const q = filter.trim().toLowerCase();
    return q ? list.filter((p) => `#${p.number} ${p.title} ${p.head} ${p.author}`.toLowerCase().includes(q)) : list;
  });
  const closed = $derived(ui.isCollapsed("pulls") && !filter);
</script>

<div class="head">
  <button class="section" onclick={() => ui.toggle("pulls")}>
    <span class="caret">{closed ? "▸" : "▾"}</span>
    <span class="sname">Pull requests</span>
    <span class="count">{loading ? "…" : list.length}</span>
  </button>
  <button class="mini new" title="Create a pull request" onclick={oncreate}>＋</button>
</div>
{#if !closed}
  {#if error}
    <div class="note">{error}</div>
  {:else if !loading && !shown.length}
    <div class="note">No open pull requests.</div>
  {/if}
  {#each shown as pr (pr.number)}
    <button class="pr" class:sel={selected === pr.number} onclick={() => onselect(pr)} title={`${pr.title}\n${pr.head} → ${pr.base}`}>
      <Avatar name={pr.author} email={pr.author} picture={pr.authorAvatar} size={18} />
      <span class="t">
        <span class="title">{pr.title}</span>
        <span class="sub">#{pr.number} · {pr.head}{pr.draft ? " · draft" : ""}</span>
      </span>
    </button>
  {/each}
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
    width: 10px;
    flex: 0 0 10px;
    font-size: 10px;
  }
  .sname {
    flex: 1;
  }
  .count {
    font-size: 11px;
    font-weight: 400;
    background: var(--hover);
    border-radius: 8px;
    padding: 0 7px;
  }
  .new {
    padding: 0 7px;
    margin: 4px 8px 0 0;
    font-size: 12px;
  }
  .pr {
    all: unset;
    box-sizing: border-box;
    width: 100%;
    display: flex;
    gap: 8px;
    align-items: center;
    padding: 5px 10px 5px 22px;
    cursor: pointer;
    border-radius: 6px;
  }
  .pr:hover {
    background: var(--hover, rgba(255, 255, 255, 0.05));
  }
  .pr.sel {
    background: color-mix(in srgb, var(--accent) 22%, transparent);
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
  }
  .note {
    font-size: 11.5px;
    color: var(--muted);
    padding: 4px 12px 6px 22px;
    line-height: 1.4;
  }
</style>
