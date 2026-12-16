<script lang="ts" module>
  export interface MenuItem {
    label?: string;
    /** Section separator when true (label ignored). */
    separator?: boolean;
    /** Small grey header line. */
    header?: string;
    hint?: string;
    disabled?: boolean;
    danger?: boolean;
    run?: () => unknown;
    /** Opens a submenu to the side instead of running. */
    children?: MenuItem[];
  }
</script>

<script lang="ts">
  let { items, x, y, onclose }: { items: MenuItem[]; x: number; y: number; onclose: () => void } = $props();

  let el = $state<HTMLDivElement>();
  let pos = $state({ left: 0, top: 0 });

  $effect(() => {
    // keep the menu inside the window
    const w = el?.offsetWidth ?? 300;
    const h = el?.offsetHeight ?? 200;
    pos = {
      left: Math.max(4, Math.min(x, window.innerWidth - w - 8)),
      top: Math.max(4, Math.min(y, window.innerHeight - h - 8)),
    };
  });

  // the open submenu: which item, and where
  let sub = $state<{ i: number; left: number; top: number } | null>(null);
  let subEl = $state<HTMLDivElement>();
  function openSub(e: Event, i: number) {
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    const w = subEl?.offsetWidth ?? 260;
    const right = r.right + 4 + w < window.innerWidth;
    sub = { i, left: right ? r.right + 4 : Math.max(4, r.left - w - 4), top: r.top - 6 };
  }
  $effect(() => {
    // keep the submenu inside the window once its size is known
    if (!sub || !subEl) return;
    const h = subEl.offsetHeight;
    if (sub.top + h > window.innerHeight - 8) sub.top = Math.max(4, window.innerHeight - h - 8);
  });

  function pick(item: MenuItem) {
    if (item.disabled || !item.run) return;
    onclose();
    item.run();
  }
</script>

<svelte:window onkeydown={(e) => e.key === "Escape" && onclose()} />

<div class="backdrop" role="presentation" onpointerdown={onclose} oncontextmenu={(e) => { e.preventDefault(); onclose(); }}></div>
<div class="menu" bind:this={el} style="left:{pos.left}px; top:{pos.top}px" role="menu">
  {#each items as item, i (i)}
    {#if item.separator}
      <div class="sep"></div>
    {:else if item.header}
      <div class="header">{item.header}</div>
    {:else}
      <button
        class="item"
        class:danger={item.danger}
        class:open={sub?.i === i}
        disabled={item.disabled}
        onclick={(e) => (item.children ? openSub(e, i) : pick(item))}
        onpointerenter={(e) => (item.children && !item.disabled ? openSub(e, i) : (sub = null))}
        role="menuitem"
        aria-haspopup={item.children ? "menu" : undefined}
      >
        <span>{item.label}</span>
        {#if item.hint}<span class="hint">{item.hint}</span>{/if}
        {#if item.children}<span class="arrow" aria-hidden="true">›</span>{/if}
      </button>
    {/if}
  {/each}
</div>
{#if sub && items[sub.i]?.children}
  <div class="menu submenu" bind:this={subEl} style="left:{sub.left}px; top:{sub.top}px" role="menu">
    {#each items[sub.i].children! as item, j (j)}
      {#if item.separator}
        <div class="sep"></div>
      {:else if item.header}
        <div class="header">{item.header}</div>
      {:else}
        <button class="item" class:danger={item.danger} disabled={item.disabled} onclick={() => pick(item)} role="menuitem">
          <span>{item.label}</span>
          {#if item.hint}<span class="hint">{item.hint}</span>{/if}
        </button>
      {/if}
    {/each}
  </div>
{/if}

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 50;
  }
  .menu {
    position: fixed;
    z-index: 51;
    min-width: 280px;
    max-width: 520px;
    padding: 6px;
    background: var(--menu-bg);
    border: 1px solid var(--line);
    border-radius: 10px;
    box-shadow: 0 12px 40px rgba(0, 0, 0, 0.45);
    backdrop-filter: blur(20px);
  }
  .item {
    all: unset;
    display: flex;
    justify-content: space-between;
    gap: 16px;
    width: calc(100% - 20px);
    padding: 7px 10px;
    border-radius: 6px;
    cursor: default;
    font-size: 13px;
  }
  .item:hover:not(:disabled) {
    background: var(--fill);
    color: white;
  }
  .item:disabled {
    opacity: 0.45;
  }
  .item.danger:not(:disabled) {
    color: var(--bad);
  }
  .item.danger:hover:not(:disabled) {
    background: var(--fill-bad);
    color: white;
  }
  .submenu {
    min-width: 240px;
    z-index: 52;
  }
  .item.open:not(:disabled) {
    background: var(--hover);
  }
  .arrow {
    margin-left: auto;
    color: var(--muted);
  }
  .hint {
    color: var(--muted);
    font-size: 11px;
  }
  .item:hover:not(:disabled) .hint {
    color: rgba(255, 255, 255, 0.8);
  }
  .sep {
    height: 1px;
    background: var(--line);
    margin: 5px 4px;
  }
  .header {
    font-size: 11px;
    color: var(--muted);
    padding: 6px 10px 2px;
  }
</style>
