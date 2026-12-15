<script lang="ts" generics="K extends Key">
  // A message with <b>, <code> or <em> in it.
  import { template, type Args, type Key } from "./i18n/index.svelte";
  import { richParts, type RichPart } from "./i18n/format";

  let { k, args }: { k: K } & (Args<K> extends [infer P] ? { args: P } : { args?: undefined }) = $props();
  const parts = $derived(richParts(template(k), args as Record<string, string | number> | undefined));
</script>

{#snippet show(list: RichPart[])}{#each list as p, i (i)}{#if typeof p === "string"}{p}{:else if p.tag === "b"}<strong>{@render show(p.parts)}</strong>{:else if p.tag === "code"}<code>{@render show(p.parts)}</code>{:else}<em>{@render show(p.parts)}</em>{/if}{/each}{/snippet}{@render show(parts)}

<style>
  code {
    font-family: var(--mono);
  }
  em {
    font-style: normal;
    color: var(--muted);
  }
</style>
