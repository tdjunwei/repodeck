<script lang="ts">
  // The commits that changed one file, and what the chosen one did to it.
  import { t } from "./i18n/index.svelte";
  import { api, errorText, formatDate, relativeTime, type FileCommit, type FileHistory } from "./api";
  import Avatar from "./Avatar.svelte";
  import DiffView from "./DiffView.svelte";

  let {
    path,
    rev,
    file,
    pictureOf,
    onjump,
  }: { path: string; rev: string; file: string; pictureOf: (email: string) => string | undefined; onjump: (sha: string) => void } = $props();

  const STEP = 200;
  let limit = $state(STEP);
  let found = $state<FileHistory | null>(null);
  let failed = $state<unknown>(null);
  let chosen = $state<string | null>(null);
  let diff = $state<string | null>(null);
  let diffLoading = $state(false);
  let list = $state<HTMLDivElement>();

  // another file or commit starts over; "load more" keeps what is shown
  let asked = "";
  $effect(() => {
    const [p, r, f, n] = [path, rev, file, limit];
    const what = JSON.stringify([p, r, f]);
    if (what !== asked) {
      asked = what;
      found = null;
      chosen = null;
      if (n !== STEP) {
        limit = STEP;
        return;
      }
    }
    failed = null;
    let stale = false;
    api.fileHistory(p, r, f, n).then(
      (h) => {
        if (stale) return;
        found = h;
        chosen ??= h.commits[0]?.sha ?? null;
      },
      (e) => stale || (failed = e),
    );
    return () => (stale = true);
  });

  const commit = $derived<FileCommit | undefined>(found?.commits.find((c) => c.sha === chosen));
  $effect(() => {
    const c = commit;
    diff = null;
    if (!c) return;
    let stale = false;
    diffLoading = true;
    api
      .commitFileDiff(path, c.sha, c.path, c.orig)
      .catch(errorText)
      .then((d) => {
        if (stale) return;
        diff = d;
        diffLoading = false;
      });
    return () => (stale = true);
  });

  function onKey(e: KeyboardEvent) {
    if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
    if (/^(INPUT|TEXTAREA|SELECT)$/.test((e.target as HTMLElement).tagName) || document.querySelector(".overlay, dialog[open], .menu")) return;
    const all = found?.commits ?? [];
    const next = all[all.findIndex((c) => c.sha === chosen) + (e.key === "ArrowDown" ? 1 : -1)];
    e.preventDefault();
    if (!next) return;
    chosen = next.sha;
    list?.querySelector(`[data-sha="${next.sha}"]`)?.scrollIntoView({ block: "nearest" });
  }
</script>

<svelte:window onkeydown={onKey} />

<div class="history">
  {#if failed}
    <div class="note">{errorText(failed)}</div>
  {:else if !found}
    <div class="note">{t("repo.loadingHistory")}</div>
  {:else if !found.commits.length}
    <div class="note">{t("file.noHistory")}</div>
  {:else}
    <div class="list" bind:this={list}>
      {#each found.commits as c (c.sha)}
        <button class="commit" class:sel={c.sha === chosen} data-sha={c.sha} aria-pressed={c.sha === chosen} onclick={() => (chosen = c.sha)}>
          <Avatar name={c.author} email={c.email} picture={pictureOf(c.email)} size={20} />
          <span class="subject" title={c.subject}>{c.subject || c.sha.slice(0, 7)}</span>
          {#if c.orig}<span class="was" title={`${c.orig} → ${c.path}`}>← {c.orig}</span>{/if}
          <span class="author">{c.author}</span>
          <span class="when" title={formatDate(c.time)}>{relativeTime(c.time)}</span>
        </button>
      {/each}
      {#if found.truncated}
        <button class="more" onclick={() => (limit += STEP)}>{t("file.more")}</button>
      {/if}
    </div>
    {#if commit}
      <div class="bar">
        <code>{commit.sha.slice(0, 7)}</code>
        <span class="bar-path" title={commit.path}>{commit.path}</span>
        <button onclick={() => onjump(commit!.sha)}>{t("file.showCommit")}</button>
      </div>
    {/if}
    <div class="diff"><DiffView {diff} loading={diffLoading} /></div>
  {/if}
</div>

<style>
  .history {
    height: 100%;
    display: flex;
    flex-direction: column;
  }
  .note {
    padding: 16px;
    color: var(--muted);
  }
  .list {
    flex: 0 1 auto;
    max-height: 40%;
    overflow: auto;
  }
  .commit {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    padding: 4px 10px;
    border: 0;
    border-radius: 0;
    background: transparent;
    text-align: left;
    font-size: 12.5px;
  }
  .commit:hover {
    background: var(--hover);
  }
  .commit.sel {
    background: var(--selected);
  }
  .subject {
    flex: 1 1 0;
    min-width: 60px;
  }
  .subject,
  .was,
  .author {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .was {
    flex: 0 1 auto;
    max-width: 30%;
    font-family: var(--mono);
    font-size: 11.5px;
    color: var(--muted);
  }
  .author {
    flex: 0 1 120px;
    color: var(--muted);
  }
  .when {
    flex: 0 0 auto;
    min-width: 64px;
    text-align: right;
    color: var(--muted);
    font-size: 11.5px;
  }
  .more {
    margin: 6px 10px;
  }
  .bar {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 4px 10px;
    border-block: 1px solid var(--line);
    background: var(--panel);
    font-size: 12px;
  }
  .bar-path {
    flex: 1;
    min-width: 0;
    font-family: var(--mono);
    color: var(--muted);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .bar button {
    flex: 0 0 auto;
  }
  .diff {
    flex: 1;
    min-height: 0;
  }
</style>
