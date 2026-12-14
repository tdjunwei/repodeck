<script lang="ts" generics="T extends { path: string; status?: string }">
  // Changed files as paths or as a folder tree (see fileTree.ts); each file row is the caller's.
  import type { Snippet } from "svelte";
  import Icon from "./Icon.svelte";
  import { fileRows } from "./fileTree";
  import { ui } from "./ui.svelte";

  let { files, item }: { files: T[]; item: Snippet<[T, number]> } = $props();

  let closed = $state(new Set<string>());
  const rows = $derived(fileRows(files, ui.fileView, ui.fileSort, closed));

  function toggle(path: string) {
    const next = new Set(closed);
    if (next.has(path)) next.delete(path);
    else next.add(path);
    closed = next;
  }
</script>

{#each rows as r (r.kind === "dir" ? "d:" + r.path : "f:" + r.file.path)}
  {#if r.kind === "dir"}
    <button class="dir" style="--depth:{r.depth}" title={r.path} onclick={() => toggle(r.path)}>
      <span class="caret" class:open={r.open}><Icon name="chevron" size={12} /></span>
      <span class="dname">{r.name}</span>
      {#if !r.open}<span class="cnt">{r.count}</span>{/if}
    </button>
  {:else}
    <div class="frow-wrap" style="--depth:{r.depth}">{@render item(r.file, r.depth)}</div>
  {/if}
{/each}

<style>
  .dir {
    all: unset;
    box-sizing: border-box;
    width: 100%;
    display: flex;
    align-items: center;
    gap: 5px;
    padding: 3px 8px 3px calc(8px + var(--depth) * 14px);
    cursor: pointer;
    color: var(--muted);
    font-size: 12px;
    border-radius: 5px;
  }
  .dir:hover {
    background: var(--hover);
    color: var(--fg);
  }
  .caret {
    display: inline-flex;
    transition: transform 0.12s ease;
  }
  .caret.open {
    transform: rotate(90deg);
  }
  .dname {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .cnt {
    margin-left: auto;
    font-size: 11px;
    background: var(--hover);
    border-radius: 8px;
    padding: 0 6px;
  }
  .frow-wrap {
    padding-left: calc(var(--depth) * 14px);
  }
</style>
