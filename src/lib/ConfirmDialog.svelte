<script lang="ts">
  // A yes-or-no question (dialog.svelte.ts), above everything else in the window.
  import { isWebviewKey, type Question } from "./dialog.svelte";

  let { question }: { question: Question } = $props();
  let box: HTMLDialogElement;
  let yes: HTMLButtonElement;
  let no: HTMLButtonElement;

  $effect(() => {
    const el = box;
    el.showModal(); // keeps clicks out of the rest, and gives the focus back when closed
    (question.careful ? no : yes).focus();
    return () => el.close();
  });

  // Every key comes here first, wherever the focus is: nothing behind the question may
  // act on it (Esc would also close the settings).
  function onKey(e: KeyboardEvent) {
    e.stopPropagation();
    if (e.key === "Escape") {
      e.preventDefault();
      question.answer(false);
    } else if (e.key === "Tab") {
      e.preventDefault();
      (document.activeElement === no ? yes : no).focus();
    } else if (isWebviewKey(e)) e.preventDefault();
  }
</script>

<svelte:window onkeydowncapture={onKey} />

<dialog
  bind:this={box}
  aria-labelledby="question-text"
  oncancel={(e) => (e.preventDefault(), question.answer(false))}
  onpointerdown={(e) => e.target === box && question.answer(false)}
>
  <div class="body">
    <p id="question-text">{question.text}</p>
    <div class="actions">
      <button bind:this={no} onclick={() => question.answer(false)}>{question.no}</button>
      <button bind:this={yes} class={question.careful ? "danger" : "primary"} onclick={() => question.answer(true)}>{question.yes}</button>
    </div>
  </div>
</dialog>

<style>
  dialog {
    width: 440px;
    max-width: calc(100vw - 40px);
    max-height: calc(100vh - 40px);
    padding: 0;
    color: inherit;
    background: var(--panel);
    border: 1px solid var(--line);
    border-radius: 12px;
  }
  dialog::backdrop {
    background: rgba(0, 0, 0, 0.45);
  }
  .body {
    display: flex;
    flex-direction: column;
    gap: 18px;
    padding: 18px 20px;
  }
  p {
    margin: 0;
    line-height: 1.5;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }
  .danger {
    color: white;
    background: var(--fill-bad);
    border-color: transparent;
  }
  button:focus {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
</style>
