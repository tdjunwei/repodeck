<script lang="ts">
  import { openUrl } from "@tauri-apps/plugin-opener";
  import type { Release } from "./api";

  let { release, onjump, onclose }: { release: Release; onjump?: () => void; onclose: () => void } = $props();
</script>

<div class="rel">
  <div class="top">
    <span class="muted small">{release.draft ? "Draft release" : release.prerelease ? "Pre-release" : "Release"}</span>
    <span class="spacer"></span>
    <button class="mini" onclick={() => openUrl(release.url)}>Open on GitHub</button>
    <button class="mini" onclick={onclose} title="Back to commit details">✕</button>
  </div>
  <h3>{release.name}</h3>
  <div class="muted small">
    <code>{release.tag}</code>
    {#if release.author} · {release.author}{/if}
    {#if release.publishedAt} · {new Date(release.publishedAt).toLocaleString()}{/if}
  </div>
  {#if onjump}<div><button class="mini" onclick={onjump}>Go to its commit</button></div>{/if}
  {#if release.body.trim()}<pre class="text">{release.body}</pre>{:else}<div class="muted small">No release notes.</div>{/if}
  {#if release.assets.length}
    <div class="label">Files</div>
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
