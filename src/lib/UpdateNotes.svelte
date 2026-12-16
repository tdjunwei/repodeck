<script lang="ts">
  import { t } from "./i18n/index.svelte";
  // What a new version changes, before installing it. The notes are the release's own, in English.
  import CloseButton from "./CloseButton.svelte";
  import Markdown from "./Markdown.svelte";

  let { version, notes, oninstall, onclose }: { version: string; notes: string; oninstall: () => void; onclose: () => void } = $props();
  let box: HTMLDialogElement;
  let first: HTMLButtonElement;

  $effect(() => {
    const el = box;
    el.showModal();
    first.focus({ preventScroll: true });
    return () => el.close();
  });

  // Esc closes this only, not the settings behind it; other shortcuts must not act on what is behind either
  function onKey(e: KeyboardEvent) {
    if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      onclose();
    } else if (e.key === "F5" || e.metaKey || e.ctrlKey) {
      e.stopPropagation();
      // copying the text stays possible
      if (!["c", "a"].includes(e.key.toLowerCase())) e.preventDefault();
    }
  }
</script>

<svelte:window onkeydowncapture={onKey} />

<dialog
  bind:this={box}
  aria-labelledby="notes-title"
  oncancel={(e) => (e.preventDefault(), onclose())}
  onpointerdown={(e) => e.target === box && onclose()}
>
  <div class="in">
    <header>
      <h2 id="notes-title">{t("main.notesTitle", { version })}</h2>
      <CloseButton onclick={onclose} />
    </header>
    <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
    <div class="notes" tabindex="0" role="region" aria-labelledby="notes-title"><Markdown text={notes} /></div>
    <div class="actions">
      <button onclick={onclose}>{t("common.close")}</button>
      <button bind:this={first} class="primary" onclick={oninstall}>{t("main.install")}</button>
    </div>
  </div>
</dialog>

<style>
  dialog {
    width: 680px;
    max-width: calc(100vw - 40px);
    max-height: calc(100vh - 60px);
    padding: 0;
    color: inherit;
    background: var(--panel);
    border: 1px solid var(--line);
    border-radius: 12px;
    overflow: hidden;
  }
  dialog::backdrop {
    background: rgba(0, 0, 0, 0.45);
  }
  .in {
    display: flex;
    flex-direction: column;
    gap: 14px;
    max-height: calc(100vh - 62px);
    padding: 18px 20px;
    box-sizing: border-box;
  }
  header {
    display: flex;
    align-items: center;
  }
  h2 {
    margin: 0;
    font-size: 17px;
  }
  .notes {
    flex: 0 1 auto;
    min-height: 0;
    overflow-y: auto;
    padding-right: 10px;
    outline: none;
  }
  .notes:focus-visible {
    box-shadow: inset 2px 0 var(--accent);
    padding-left: 10px;
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }
</style>
