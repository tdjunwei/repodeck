<script lang="ts" module>
  // last answer per repo: shown at once while a fresh one loads quietly
  const cache = new Map<string, { connected: boolean; list: import("./api").JiraIssue[]; error: unknown }>();
</script>

<script lang="ts">
  import { t } from "./i18n/index.svelte";
  // Jira issues assigned to me, for the repo's profile (shown only when it has a Jira account).
  import { api, errorText, type JiraIssue } from "./api";
  import Icon from "./Icon.svelte";
  import { ui } from "./ui.svelte";
  import { app } from "./store.svelte";
  import { keyInBranch } from "./jira";

  let {
    path,
    branch = null,
    selected,
    filter = "",
    reload = 0,
    onselect,
  }: {
    path: string;
    branch?: string | null;
    selected: string | null;
    filter?: string;
    reload?: number;
    onselect: (key: string) => void;
  } = $props();

  let connected = $state(false);
  let list = $state<JiraIssue[]>([]);
  let error = $state<unknown>(null); // as it came, so it follows the language
  let loaded = $state(false);

  async function load(p: string) {
    let next: { connected: boolean; list: JiraIssue[]; error: unknown };
    try {
      const r = await api.jiraMyIssues(p);
      next = { connected: r.connected, list: r.issues, error: null };
    } catch (e) {
      next = { connected: true, list: [], error: e };
    }
    cache.set(p, next);
    if (p !== path) return;
    if (next.connected !== connected) connected = next.connected;
    if (JSON.stringify(next.list) !== JSON.stringify(list)) list = next.list;
    if (next.error !== error) error = next.error;
    loaded = true;
  }

  let shownFor = "";
  $effect(() => {
    const p = path;
    if (p !== shownFor) {
      shownFor = p;
      const c = cache.get(p);
      connected = c?.connected ?? false;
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

  const branchKey = $derived(keyInBranch(branch));
  const shown = $derived.by(() => {
    const q = filter.trim().toLowerCase();
    return q ? list.filter((i) => `${i.key} ${i.summary} ${i.status}`.toLowerCase().includes(q)) : list;
  });
  const closed = $derived(ui.isCollapsed("jira") && !filter);
</script>

{#if connected}
  <div class="head" class:open-head={!closed}>
    <button class="section" onclick={() => ui.toggle("jira")}>
      <span class="caret" class:open={!closed}><Icon name="chevron" size={13} /></span>
      <Icon name="jira" size={13} />
      <span class="sname">{t("jira.title")}</span>
      <span class="count">{loaded ? list.length : ""}</span>
    </button>
  </div>
  {#if !closed}
    <div class="sec-body">
      {#if branchKey}
        <button class="pr" class:sel={selected === branchKey} onclick={() => onselect(branchKey)} title={t("jira.branchTip")}>
          <span class="key">{branchKey}</span>
          <span class="t"><span class="title">{t("jira.branchIssue")}</span></span>
        </button>
      {/if}
      {#if error}
        <div class="note">{errorText(error)}</div>
      {:else if !shown.length}
        <div class="note">{loaded ? (filter ? t("jira.noMatch") : t("jira.empty")) : t("jira.loading")}</div>
      {/if}
      {#each shown as i (i.key)}
        <button class="pr" class:sel={selected === i.key} onclick={() => onselect(i.key)} title={`${i.key} ${i.summary}\n${i.issueType} · ${i.status}`}>
          <span class="key">{i.key}</span>
          <span class="t"><span class="title">{i.summary}</span></span>
          <span class="pill {i.statusCategory}">{i.status}</span>
        </button>
      {/each}
    </div>
  {/if}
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
    flex: 1;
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
  .key {
    font-family: var(--mono);
    font-size: 11px;
    color: var(--accent);
    flex: 0 0 auto;
  }
  .pill {
    flex: 0 0 auto;
    font-size: 10.5px;
    padding: 0 6px;
    border-radius: 8px;
    background: var(--hover);
    color: var(--muted);
    white-space: nowrap;
  }
  .pill.indeterminate {
    background: color-mix(in srgb, #4c9aff 25%, transparent);
    color: var(--fg);
  }
  .pill.done {
    background: color-mix(in srgb, #36b37e 25%, transparent);
    color: var(--fg);
  }
  .here {
    font-size: 11px;
    color: var(--muted);
    padding: 4px 10px 0;
  }
</style>
