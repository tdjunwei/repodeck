<script lang="ts">
  // A file as it was in one commit, with the commit each line came with.
  import { t } from "./i18n/index.svelte";
  import { api, errorText, formatDate, relativeTime, type Blame } from "./api";

  let { path, rev, file, note, onjump }: { path: string; rev: string; file: string; note?: string; onjump: (sha: string) => void } = $props();

  let blame = $state.raw<Blame | null>(null);
  let failed = $state<unknown>(null);
  $effect(() => {
    let stale = false;
    blame = null;
    failed = null;
    api.fileBlame(path, rev, file).then(
      (b) => stale || (blame = b),
      (e) => stale || (failed = e),
    );
    return () => (stale = true);
  });
</script>

<div class="blame">
  {#if failed}
    <div class="note">{errorText(failed)}</div>
  {:else if !blame}
    <div class="note">{t("file.loadingBlame")}</div>
  {:else if blame.binary}
    <div class="note">{t("file.binary")}</div>
  {:else if !blame.blocks.length}
    <div class="note">{t("file.empty")}</div>
  {:else}
    {#if note}<div class="note top">{note}</div>{/if}
    <table>
      <tbody>
        {#each blame.blocks as b (b.start)}
          {#each b.lines as line, i (i)}
            <tr class:first={i === 0}>
              {#if i === 0}
                <td class="who" rowspan={b.lines.length}>
                  <button onclick={() => onjump(b.sha)} title={`${b.subject}\n${b.author} · ${formatDate(b.time)}\n${b.sha.slice(0, 10)}\n${t("file.showCommit")}`}>
                    <span class="name">{b.author}</span>
                    <span class="when">{relativeTime(b.time)}</span>
                  </button>
                </td>
              {/if}
              <td class="no">{b.start + i}</td>
              <td class="code">{line}</td>
            </tr>
          {/each}
        {/each}
      </tbody>
    </table>
    {#if blame.truncated}<div class="note">{t("file.blameCut")}</div>{/if}
  {/if}
</div>

<style>
  .blame {
    overflow: auto;
    height: 100%;
    font-family: var(--mono);
    font-size: 12px;
    background: var(--bg);
  }
  .note {
    padding: 16px;
    color: var(--muted);
    font-family: var(--sans);
  }
  .note.top {
    padding: 6px 10px;
    border-bottom: 1px solid var(--line);
  }
  table {
    border-collapse: collapse;
    width: 100%;
  }
  td {
    padding: 0 6px;
    line-height: 18px;
    vertical-align: top;
  }
  tr.first td {
    border-top: 1px solid var(--line);
  }
  .who {
    width: 190px;
    min-width: 190px;
    max-width: 190px;
    padding: 0;
    border-right: 1px solid var(--line);
    font-family: var(--sans);
  }
  .who button {
    position: sticky;
    top: 0;
    display: flex;
    gap: 8px;
    width: 100%;
    height: 18px;
    padding: 0 8px;
    border: 0;
    border-radius: 0;
    background: transparent;
    font-size: 11.5px;
    line-height: 18px;
  }
  .who button:hover {
    background: var(--hover);
  }
  .name {
    flex: 1;
    min-width: 0;
    text-align: left;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .when {
    flex: 0 0 auto;
    color: var(--muted);
  }
  .no {
    width: 1%;
    white-space: pre;
    text-align: right;
    color: var(--muted);
    user-select: none;
  }
  .code {
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
</style>
