<script lang="ts">
  // Change a commit's message.
  import { onMount } from "svelte";
  import { api, errorText } from "./api";

  let {
    path,
    sha,
    isHead,
    onclose,
    ondone,
  }: { path: string; sha: string; isHead: boolean; onclose: () => void; ondone: () => void } = $props();

  let message = $state("");
  let pushed = $state(false);
  let busy = $state(false);
  let error = $state<string | null>(null);

  onMount(async () => {
    try {
      const [d, p] = await Promise.all([api.commitDetail(path, sha), api.commitPushed(path, sha)]);
      message = d.message.trimEnd();
      pushed = p;
    } catch (e) {
      error = errorText(e);
    }
  });

  async function save() {
    busy = true;
    error = null;
    try {
      await api.rewordCommit(path, sha, message);
      ondone();
    } catch (e) {
      error = errorText(e);
    } finally {
      busy = false;
    }
  }
</script>

<svelte:window onkeydown={(e) => e.key === "Escape" && !busy && onclose()} />

<div class="overlay" role="presentation" onpointerdown={(e) => e.target === e.currentTarget && !busy && onclose()}>
  <div class="dialog">
    <h2>Edit commit message <code>{sha.slice(0, 7)}</code></h2>
    {#if pushed}
      <div class="warn">
        This commit is already pushed. Changing it rewrites history: you'll have to force push, and anyone who pulled it
        must reset their copy.
      </div>
    {/if}
    {#if !isHead}
      <div class="muted">The commits after it get new IDs too; their files and authors stay the same.</div>
    {/if}
    <!-- svelte-ignore a11y_autofocus -->
    <textarea bind:value={message} rows="10" autofocus></textarea>
    {#if error}<div class="error">{error}</div>{/if}
    <div class="actions">
      <button onclick={onclose} disabled={busy}>Cancel</button>
      <button class="primary" onclick={save} disabled={busy || !message.trim()}>{busy ? "Saving…" : "Save message"}</button>
    </div>
  </div>
</div>

<style>
  .overlay {
    position: fixed;
    inset: 0;
    background: rgba(0, 0, 0, 0.45);
    display: grid;
    place-items: center;
    z-index: 60;
  }
  .dialog {
    width: 600px;
    max-width: calc(100vw - 40px);
    background: var(--panel);
    border: 1px solid var(--line);
    border-radius: 12px;
    padding: 18px 20px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  h2 {
    margin: 0;
    font-size: 16px;
  }
  code,
  textarea {
    font-family: var(--mono);
  }
  textarea {
    font-size: 12.5px;
    resize: vertical;
  }
  .warn {
    font-size: 12px;
    color: var(--warn);
    line-height: 1.5;
  }
  .muted {
    font-size: 12px;
    color: var(--muted);
  }
  .error {
    font-size: 12px;
    color: var(--bad);
    white-space: pre-wrap;
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }
</style>
