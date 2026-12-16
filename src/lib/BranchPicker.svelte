<script lang="ts">
  // A branch to choose by typing part of its name. Leaving without choosing keeps the one that was set.
  import { tick } from "svelte";
  import { t } from "./i18n/index.svelte";
  import { pickFilter } from "./pickFilter";

  let {
    value = $bindable(),
    options,
    label,
    show = (o) => o,
  }: { value: string; options: string[]; label: string; show?: (option: string) => string } = $props();

  const id = $props.id();
  let input: HTMLInputElement;
  let list = $state<HTMLUListElement>();
  let open = $state(false);
  let typed = $state<string | null>(null); // null: nothing typed since it opened, so everything is listed
  let active = $state(0);
  const found = $derived(pickFilter(options, typed ?? "", show));

  async function reveal(at: number, block: ScrollLogicalPosition = "nearest") {
    active = at;
    await tick();
    list?.children[at]?.scrollIntoView({ block });
  }
  function start() {
    if (open) return;
    open = true;
    typed = null;
    input.select();
    reveal(Math.max(0, options.indexOf(value)), "center");
  }
  function close() {
    open = false;
    typed = null;
    input.value = show(value);
  }
  function pick(option: string) {
    value = option;
    close();
  }
  function leave() {
    if (document.activeElement === input) return; // the whole window lost the focus, not this field
    const exact = typed !== null && options.find((o) => show(o) === typed!.trim());
    if (exact) value = exact;
    close();
  }
  function onkeydown(e: KeyboardEvent) {
    if (e.isComposing) {
      e.stopPropagation(); // Esc drops the characters being composed, it doesn't close the dialog
      return;
    }
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      if (!open) start();
      else if (found.length) reveal((active + (e.key === "ArrowDown" ? 1 : found.length - 1)) % found.length);
    } else if (e.key === "Enter" && open) {
      e.preventDefault();
      if (found[active] !== undefined) pick(found[active]);
    } else if (e.key === "Escape" && open) {
      e.stopPropagation(); // the list only, not the dialog
      e.preventDefault();
      close();
    }
  }
</script>

<div class="picker">
  <input
    bind:this={input}
    value={show(value)}
    title={show(value)}
    role="combobox"
    aria-label={label}
    aria-expanded={open}
    aria-controls="{id}-list"
    aria-autocomplete="list"
    aria-activedescendant={open && found.length ? `${id}-${active}` : undefined}
    autocomplete="off"
    autocapitalize="off"
    spellcheck="false"
    onclick={start}
    onblur={leave}
    oninput={() => {
      open = true;
      typed = input.value;
      reveal(0);
    }}
    {onkeydown}
  />
  <svg viewBox="0 0 16 16" width="12" height="12" aria-hidden="true"><path d="M4 6l4 4 4-4" /></svg>
  {#if open}
    <!-- the press must not take the focus, or leaving the field closes the list before the click -->
    <div class="menu" role="presentation" onpointerdown={(e) => e.preventDefault()} onmousedown={(e) => e.preventDefault()}>
      <!-- tabindex: a list that scrolls would be a stop of its own for Tab -->
      <ul bind:this={list} id="{id}-list" tabindex="-1" role="listbox" aria-label={label}>
        {#each found as o, i (o)}
          <!-- svelte-ignore a11y_click_events_have_key_events -->
          <li id="{id}-{i}" role="option" aria-selected={o === value} class:active={i === active} onpointermove={() => (active = i)} onclick={() => pick(o)}>
            {show(o)}
          </li>
        {/each}
      </ul>
      {#if !found.length}<div class="none">{t("common.noneMatch", { text: (typed ?? "").trim() })}</div>{/if}
    </div>
  {/if}
</div>

<style>
  .picker {
    position: relative;
    font-size: 13px;
    color: var(--fg);
  }
  input {
    width: 100%;
    padding-right: 26px;
    text-overflow: ellipsis;
  }
  svg {
    position: absolute;
    right: 9px;
    top: 50%;
    transform: translateY(-50%);
    fill: none;
    stroke: var(--muted);
    stroke-width: 1.6;
    pointer-events: none;
  }
  .menu {
    position: absolute;
    z-index: 5;
    top: calc(100% + 4px);
    left: 0;
    right: 0;
    background: var(--panel);
    border: 1px solid var(--line);
    border-radius: 8px;
    box-shadow: 0 8px 24px rgba(0, 0, 0, 0.35);
    overflow: hidden;
  }
  ul {
    margin: 0;
    padding: 4px;
    list-style: none;
    max-height: min(240px, 35vh);
    overflow-y: auto;
  }
  ul:empty {
    display: none;
  }
  li {
    padding: 5px 8px;
    border-radius: 5px;
    overflow-wrap: anywhere;
    cursor: default;
  }
  li.active {
    background: var(--selected);
  }
  li[aria-selected="true"] {
    font-weight: 600;
  }
  .none {
    padding: 8px 12px;
    color: var(--muted);
    overflow-wrap: anywhere;
  }
</style>
