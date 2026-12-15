<script lang="ts" module>
  import type { CommitDetail } from "./api";
  // full messages already read, per repo and commit
  const details = new Map<string, CommitDetail>();
</script>

<script lang="ts">
  import { t } from "./i18n/index.svelte";
  // A floating card with a commit's full message, shown while hovering it in the history.
  import { api, formatDate, relativeTime } from "./api";
  import Avatar from "./Avatar.svelte";

  let {
    path,
    commit,
    anchor,
    picture,
    onenter,
    onleave,
  }: {
    path: string;
    commit: { sha: string; author: string; email: string; time: number; subject: string; refs: string[]; parents: string[] };
    /** The hovered row (viewport coordinates) and where the pointer is. */
    anchor: { x: number; top: number; bottom: number };
    picture?: string;
    /** The pointer moved onto the card (to scroll the message) or off it. */
    onenter: () => void;
    onleave: () => void;
  } = $props();

  let detail = $state<CommitDetail | null>(null);
  let w = $state(0);
  let h = $state(0);

  $effect(() => {
    const key = `${path}@${commit.sha}`;
    // read the cache into a local: reading `detail` back here would re-run this effect
    const cached = details.get(key) ?? null;
    detail = cached;
    if (!cached) {
      api.commitDetail(path, commit.sha).then((d) => {
        details.set(key, d);
        if (key === `${path}@${commit.sha}`) detail = d;
      }).catch(() => {});
    }
  });

  const body = $derived(detail ? detail.message.split("\n").slice(1).join("\n").trim() : "");

  // fade the last lines only while there is more to scroll to
  let bodyEl = $state<HTMLPreElement>();
  let more = $state(false);
  function checkMore() {
    if (bodyEl) more = bodyEl.scrollHeight - bodyEl.scrollTop - bodyEl.clientHeight > 2;
  }
  $effect(() => {
    void [body, h];
    checkMore();
  });

  const refs = $derived(commit.refs.map((r) => r.replace(/^HEAD -> /, "").replace(/^tag: /, "")).filter((r) => r !== "origin/HEAD"));
  // keep the whole card inside the window: below the row, or above it when there's no room
  // right of the pointer, or left of it: never under it, or moving on to the next commit would land on the card
  const left = $derived(anchor.x + 14 + w + 8 <= window.innerWidth ? anchor.x + 14 : Math.max(8, anchor.x - w - 14));
  const top = $derived(anchor.bottom + h + 8 > window.innerHeight ? Math.max(8, anchor.top - h - 6) : anchor.bottom + 6);
</script>

<div class="card" style="left:{left}px; top:{top}px" bind:clientWidth={w} bind:clientHeight={h} role="tooltip" onpointerenter={onenter} onpointerleave={onleave}>
  <div class="head">
    <Avatar name={commit.author} email={commit.email} {picture} size={30} />
    <div class="who">
      <div class="name">{commit.author}</div>
      <div class="meta">{relativeTime(commit.time)} · {formatDate(commit.time)}</div>
    </div>
    <code class="sha">{commit.sha.slice(0, 8)}</code>
  </div>
  <div class="subject">{commit.subject}</div>
  {#if body}<pre class="body" class:more bind:this={bodyEl} onscroll={checkMore}>{body}</pre>{/if}
  <div class="foot">
    {#each refs as r (r)}<span class="ref">{r}</span>{/each}
    {#if detail}<span class="files">{t("common.filesChanged", { n: detail.files.length })}</span>{/if}
    {#if commit.parents.length > 1}<span class="files">{t("hover.merge")}</span>{/if}
  </div>
</div>

<style>
  .card {
    position: fixed;
    z-index: 70;
    width: min(460px, calc(100vw - 16px));
    max-height: min(420px, calc(100vh - 16px));
    overflow: hidden;
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 12px 14px;
    border-radius: 12px;
    background: color-mix(in srgb, var(--panel) 92%, black);
    border: 1px solid color-mix(in srgb, var(--accent) 35%, var(--line));
    box-shadow: 0 14px 40px rgba(0, 0, 0, 0.45);
    animation: pop 0.14s ease-out;
  }
  @keyframes pop {
    from {
      opacity: 0;
      transform: translateY(4px) scale(0.98);
    }
  }
  .head {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
  }
  .who {
    flex: 1;
    min-width: 0;
  }
  .name {
    font-weight: 600;
    font-size: 13px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .meta {
    font-size: 11.5px;
    color: var(--muted);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .sha {
    font-family: var(--mono);
    font-size: 11.5px;
    color: var(--accent);
  }
  .subject {
    font-weight: 600;
    font-size: 13.5px;
    line-height: 1.4;
    overflow-wrap: anywhere;
  }
  .body {
    margin: 0;
    font-family: inherit;
    font-size: 12.5px;
    line-height: 1.5;
    color: color-mix(in srgb, var(--fg) 85%, transparent);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    overflow-y: auto;
    overscroll-behavior: contain;
    min-height: 0;
    flex: 0 1 auto;
  }
  .body.more {
    mask-image: linear-gradient(to bottom, black 85%, transparent);
  }
  .foot {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    align-items: center;
  }
  .ref {
    font-size: 11px;
    padding: 1px 7px;
    border-radius: 6px;
    background: color-mix(in srgb, var(--accent) 25%, transparent);
    max-width: 200px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .files {
    font-size: 11px;
    color: var(--muted);
  }
</style>
