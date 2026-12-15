<script lang="ts" module>
  // last answer per repo: shown at once while a fresh one loads quietly
  const cache = new Map<string, { list: import("./api").PullSummary[]; error: unknown }>();
</script>

<script lang="ts">
  import { t } from "./i18n/index.svelte";
  // Open pull requests of the repo, in the branch panel.
  import { api, errorText, type PullSummary } from "./api";
  import Avatar from "./Avatar.svelte";
  import Icon from "./Icon.svelte";
  import { ui } from "./ui.svelte";
  import { app } from "./store.svelte";
  import { cap, nounOf, refOf, siteOf } from "./site.svelte";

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
  let error = $state<unknown>(null); // as it came, so it follows the language
  let loaded = $state(false);

  async function load(p: string) {
    let next: { list: PullSummary[]; error: unknown };
    try {
      next = { list: await api.prList(p), error: null };
    } catch (e) {
      next = { list: [], error: e };
    }
    cache.set(p, next);
    if (p !== path) return;
    // only touch the screen when something changed
    if (JSON.stringify(next.list) !== JSON.stringify(list)) list = next.list;
    if (next.error !== error) error = next.error;
    loaded = true;
  }

  // a repo switch shows its last answer at once; the reload is quiet
  let shownFor = "";
  $effect(() => {
    const p = path;
    if (p !== shownFor) {
      shownFor = p;
      const c = cache.get(p);
      list = c?.list ?? [];
      error = c?.error ?? null;
      loaded = !!c;
    }
  });
  $effect(() => {
    void reload;
    void app.version;
    load(path);
  });

  const shown = $derived.by(() => {
    const q = filter.trim().toLowerCase();
    return q ? list.filter((p) => `#${p.number} ${p.title} ${p.head} ${p.author}`.toLowerCase().includes(q)) : list;
  });
  const site = $derived(siteOf(path));
  const closed = $derived(ui.isCollapsed("pulls") && !filter);
</script>

<div class="head" class:open-head={!closed}>
  <button class="section" onclick={() => ui.toggle("pulls")}>
    <span class="caret" class:open={!closed}><Icon name="chevron" size={13} /></span>
    <Icon name="pr" size={13} />
    <span class="sname">{cap(t("pulls.title", { noun: nounOf(site) }))}</span>
    <span class="count">{loaded ? list.length : ""}</span>
  </button>
  <button class="mini new" title={t("pulls.create", { noun: nounOf(site) })} onclick={oncreate}>＋</button>
</div>
{#if !closed}
  <div class="sec-body">
  {#if error}
    <div class="note">{errorText(error)}</div>
  {:else if !shown.length}
    <!-- same height while loading and when empty, so nothing below jumps -->
    <div class="note">{loaded ? (filter ? t("pulls.noMatch", { noun: nounOf(site) }) : t("pulls.empty", { noun: nounOf(site) })) : t("pulls.loading", { noun: nounOf(site) })}</div>
  {/if}
  {#each shown as pr (pr.number)}
    <button class="pr" class:sel={selected === pr.number} onclick={() => onselect(pr)} title={`${pr.title}\n${pr.head} → ${pr.base}`}>
      <Avatar name={pr.author} email={pr.author} picture={pr.authorAvatar} size={18} />
      <span class="t">
        <span class="title">{pr.title}</span>
        <span class="sub">{refOf(site, pr.number)} · {pr.head}{pr.draft ? ` · ${t("pulls.draft")}` : ""}</span>
      </span>
    </button>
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
    padding: 5px 10px 5px 10px;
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
    padding: 4px 12px 6px 10px;
    line-height: 1.4;
  }
  /* open sections: header on top while scrolling, contents on a guide line */
  .open-head .section {
    color: var(--fg);
  }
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
