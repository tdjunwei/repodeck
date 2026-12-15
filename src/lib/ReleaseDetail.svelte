<script lang="ts">
  import { t, dateTime } from "./i18n/index.svelte";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import type { Release } from "./api";

  let { release, onjump, onclose }: { release: Release; onjump?: () => void; onclose: () => void } = $props();
</script>

<div class="rel">
  <div class="top">
    <span class="muted small">{release.draft ? t("release.draft") : release.prerelease ? t("release.pre") : t("release.release")}</span>
    <span class="spacer"></span>
    <button class="mini" onclick={() => openUrl(release.url)}>{t("common.openOn", { site: "GitHub" })}</button>
    <button class="mini" onclick={onclose} title={t("common.backToCommit")}>✕</button>
  </div>
  <h3>{release.name}</h3>
  <div class="muted small">
    <code>{release.tag}</code>
    {#if release.author} · {release.author}{/if}
    {#if release.publishedAt} · {dateTime(release.publishedAt)}{/if}
  </div>
  {#if onjump}<div><button class="mini" onclick={onjump}>{t("release.goToCommit")}</button></div>{/if}
  {#if release.body.trim()}<pre class="text">{release.body}</pre>{:else}<div class="muted small">{t("release.noNotes")}</div>{/if}
  {#if release.assets.length}
    <div class="label">{t("common.files")}</div>
    {#each release.assets as a (a)}<div class="small">{a}</div>{/each}
  {/if}
</div>

<style>
  .rel {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 12px 14px 24px;
    overflow-y: auto;
    height: 100%;
    box-sizing: border-box;
  }
  .top {
    display: flex;
    gap: 8px;
    align-items: center;
  }
  .spacer {
    flex: 1;
  }
  h3 {
    margin: 0;
    font-size: 15px;
  }
  .text {
    margin: 0;
    white-space: pre-wrap;
    word-break: break-word;
    font-family: inherit;
    font-size: 12.5px;
    line-height: 1.5;
    border-top: 1px solid var(--line);
    padding-top: 8px;
  }
  .label {
    font-size: 11px;
    color: var(--muted);
    text-transform: uppercase;
    letter-spacing: 0.04em;
    margin-top: 6px;
  }
  .mini {
    padding: 2px 8px;
    font-size: 12px;
  }
  code {
    font-family: var(--mono);
  }
  .muted {
    color: var(--muted);
  }
  .small {
    font-size: 12px;
  }
</style>
