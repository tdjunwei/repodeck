<script lang="ts">
  // The ✕ in a dialog's corner: a real button, easy to see and hit.
  let { onclick, disabled = false, label = "Close" }: { onclick: () => void; disabled?: boolean; label?: string } = $props();
</script>

<button class="close" {onclick} {disabled} title={`${label} (Esc)`} aria-label={label}
  ><svg width="14" height="14" viewBox="0 0 14 14" aria-hidden="true"><path d="M3 3l8 8M11 3l-8 8" /></svg></button
>

<style>
  .close {
    margin-left: auto;
    flex: 0 0 auto;
    width: 32px;
    height: 32px;
    padding: 0;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    border-radius: 8px;
    border: 1px solid var(--line);
    background: var(--hover);
    color: var(--fg);
    cursor: pointer;
  }
  .close:disabled {
    cursor: default;
    opacity: 0.5;
  }
  svg {
    stroke: currentColor;
    stroke-width: 1.8;
    stroke-linecap: round;
  }
  .close:hover:not(:disabled) {
    background: color-mix(in srgb, var(--bad) 22%, var(--hover));
    border-color: color-mix(in srgb, var(--bad) 45%, var(--line));
  }
</style>
