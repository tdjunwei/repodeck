<script lang="ts">
  import { t } from "./i18n/index.svelte";
  import { untrack } from "svelte";
  let {
    title,
    placeholder = "",
    optional = false,
    value = "",
    confirmLabel = t("common.ok"),
    onsubmit,
    oncancel,
  }: {
    title: string;
    placeholder?: string;
    value?: string;
    confirmLabel?: string;
    /** Allow submitting an empty value. */
    optional?: boolean;
    onsubmit: (value: string) => void;
    oncancel: () => void;
  } = $props();

  // only the initial value is wanted; the dialog owns the text afterwards
  let text = $state(untrack(() => value));
  let input = $state<HTMLInputElement>();
  $effect(() => input?.focus());

  function submit(e: Event) {
    e.preventDefault();
    if (text.trim() || optional) onsubmit(text.trim());
  }
</script>

<div class="overlay" role="presentation" onpointerdown={(e) => e.target === e.currentTarget && oncancel()}>
  <form class="dialog" onsubmit={submit}>
    <div class="title">{title}</div>
    <input bind:this={input} bind:value={text} {placeholder} onkeydown={(e) => e.key === "Escape" && oncancel()} />
    <div class="actions">
      <button type="button" onclick={oncancel}>{t("common.cancel")}</button>
      <button type="submit" class="primary" disabled={!text.trim() && !optional}>{confirmLabel}</button>
    </div>
  </form>
</div>

<style>
  .overlay {
    position: fixed;
    inset: 0;
    background: rgba(0, 0, 0, 0.4);
    display: grid;
    place-items: start center;
    padding-top: 18vh;
    z-index: 60;
  }
  .dialog {
    width: 420px;
    background: var(--panel);
    border: 1px solid var(--line);
    border-radius: 12px;
    padding: 16px;
    display: flex;
    flex-direction: column;
    gap: 12px;
    box-shadow: 0 20px 60px rgba(0, 0, 0, 0.5);
  }
  .title {
    font-weight: 600;
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }
</style>
