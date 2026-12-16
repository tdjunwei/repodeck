<script lang="ts">
  // Text someone else wrote, laid out. It is drawn from the tree of markdown.ts: no {@html}, no pictures loaded.
  import { openUrl } from "@tauri-apps/plugin-opener";
  import { markdown, type Block, type Inline } from "./markdown";

  let { text, share = 1 }: { text: string; share?: number } = $props();
  const tree = $derived(markdown(text, share));

  // Links open in the browser. They carry no address of their own, or the system's right-click menu and
  // dragging could take the app's window there.
  const follow = (href: string) => void openUrl(href).catch(() => {});
</script>

{#snippet words(list: Inline[])}
  {#each list as n, i (i)}{#if n.type === "text"}{n.text}{:else if n.type === "code"}<code>{n.text}</code
      >{:else if n.type === "br"}<br />{:else if n.type === "link"}<span
        class="link"
        role="link"
        tabindex="0"
        title={n.href}
        onclick={() => follow(n.href)}
        onauxclick={(e) => e.button === 1 && follow(n.href)}
        onkeydown={(e) => e.key === "Enter" && follow(n.href)}>{@render words(n.children)}</span
      >{:else}<svelte:element this={n.type}>{@render words(n.children)}</svelte:element>{/if}{/each}
{/snippet}

{#snippet body(list: Block[])}
  {#each list as b, i (i)}
    {#if b.type === "para"}<p>{@render words(b.children)}</p>
    {:else if b.type === "heading"}<div class="h h{b.level}" role="heading" aria-level={Math.min(6, b.level + 2)}>{@render words(b.children)}</div>
    {:else if b.type === "code"}<pre>{b.text}</pre>
    {:else if b.type === "quote"}<blockquote>{@render body(b.blocks)}</blockquote>
    {:else if b.type === "rule"}<hr />
    {:else if b.type === "table"}
      <div class="wide">
        <table>
          <thead><tr>{#each b.head as c, k (k)}<th style:text-align={b.align[k]}>{@render words(c)}</th>{/each}</tr></thead>
          <tbody>
            {#each b.rows as row, r (r)}<tr>{#each row as c, k (k)}<td style:text-align={b.align[k]}>{@render words(c)}</td>{/each}</tr>{/each}
          </tbody>
        </table>
      </div>
    {:else}
      <svelte:element this={b.ordered ? "ol" : "ul"} start={b.ordered ? b.start : undefined}>
        {#each b.items as item, k (k)}
          <li class:task={item.done !== null}>
            {#if item.done !== null}<input type="checkbox" checked={item.done} disabled />{/if}
            {@render body(item.blocks)}
          </li>
        {/each}
      </svelte:element>
    {/if}
  {/each}
{/snippet}

<div class="md">{@render body(tree)}</div>

<style>
  .md {
    font-size: 14px;
    line-height: 1.6;
    overflow-wrap: anywhere;
    user-select: text;
    -webkit-user-select: text;
  }
  .md :global(> :first-child),
  .md li > :global(:first-child) {
    margin-top: 0;
  }
  .md :global(> :last-child),
  .md li > :global(:last-child) {
    margin-bottom: 0;
  }
  p,
  ul,
  ol,
  pre,
  blockquote,
  .wide {
    margin: 0 0 12px;
  }
  ul,
  ol {
    padding-left: 24px;
  }
  li {
    margin: 5px 0;
  }
  li :global(p) {
    margin-bottom: 5px;
  }
  li :global(ul),
  li :global(ol) {
    margin-bottom: 5px;
  }
  .task {
    list-style: none;
    position: relative;
  }
  .task input {
    position: absolute;
    left: -21px;
    top: 5px;
    margin: 0;
  }
  .h {
    margin: 22px 0 8px;
    font-size: 14px;
    font-weight: 700;
    line-height: 1.35;
  }
  .h1 {
    font-size: 19px;
  }
  .h2 {
    font-size: 17px;
  }
  .h3 {
    font-size: 15px;
  }
  code,
  pre {
    font-family: var(--mono);
    font-size: 12.5px;
    background: var(--hover);
    border-radius: 5px;
  }
  code {
    padding: 1px 5px;
  }
  pre {
    padding: 10px 12px;
    overflow-x: auto;
    overflow-wrap: normal;
    line-height: 1.5;
  }
  blockquote {
    padding-left: 12px;
    border-left: 3px solid var(--line);
    color: var(--muted);
  }
  hr {
    border: none;
    border-top: 1px solid var(--line);
    margin: 18px 0;
  }
  .link {
    color: var(--accent);
    cursor: pointer;
  }
  .link:hover {
    text-decoration: underline;
  }
  .wide {
    overflow-x: auto;
  }
  table {
    border-collapse: collapse;
    overflow-wrap: normal;
  }
  th,
  td {
    border: 1px solid var(--line);
    min-width: 5em; /* beside a wide column, Chinese would go one character a line */
    padding: 5px 10px;
    text-align: left;
    vertical-align: top;
  }
</style>
