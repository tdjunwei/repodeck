<script lang="ts">
  import { open } from "@tauri-apps/plugin-dialog";
  import { app } from "./store.svelte";

  let { onclose }: { onclose: () => void } = $props();

  let roots = $state<string[]>([...(app.settings?.roots ?? [])]);
  let depth = $state(app.settings?.scanDepth ?? 3);
  let limit = $state(app.settings?.graphLimit ?? 1500);

  async function addRoot() {
    const picked = await open({ directory: true, multiple: false, defaultPath: roots[0] });
    if (typeof picked === "string" && !roots.includes(picked)) roots = [...roots, picked];
  }

  async function save() {
    if (!app.settings) return;
    app.settings.roots = roots;
    app.settings.scanDepth = Math.max(1, Math.min(6, depth));
    app.settings.graphLimit = Math.max(100, Math.min(20000, limit));
    app.settings.pinned = app.settings.pinned.filter((p) => roots.some((r) => p.startsWith(r)));
    await app.saveSettings();
    onclose();
    await app.rescan();
  }
</script>

<div class="overlay" role="presentation" onpointerdown={(e) => e.target === e.currentTarget && onclose()}>
  <div class="dialog">
    <h2>Settings</h2>

    <div class="field">
      <div class="label">Folders to scan for repos</div>
      {#each roots as r, i (r)}
        <div class="root">
          <span>{r}</span>
          <button onclick={() => (roots = roots.filter((_, k) => k !== i))}>Remove</button>
        </div>
      {/each}
      <button onclick={addRoot}>+ Add folder…</button>
    </div>

    <label class="field">
      <span class="label">Scan depth (folder levels below each root)</span>
      <input type="number" min="1" max="6" bind:value={depth} />
    </label>

    <label class="field">
      <span class="label">Commits loaded in the graph</span>
      <input type="number" min="100" max="20000" step="100" bind:value={limit} />
    </label>

    <div class="actions">
      <button onclick={onclose}>Cancel</button>
      <button class="primary" onclick={save} disabled={!roots.length}>Save & rescan</button>
    </div>
  </div>
</div>

<style>
  .overlay {
    position: fixed;
    inset: 0;
    background: rgba(0, 0, 0, 0.4);
    display: grid;
    place-items: center;
    z-index: 60;
  }
  .dialog {
    width: 560px;
    background: var(--panel);
    border: 1px solid var(--line);
    border-radius: 12px;
    padding: 20px;
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  h2 {
    margin: 0;
    font-size: 16px;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .label {
    font-size: 12px;
    color: var(--muted);
  }
  .root {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 8px;
    padding: 6px 8px;
    border: 1px solid var(--line);
    border-radius: 6px;
    font-family: var(--mono);
    font-size: 12px;
  }
  input[type="number"] {
    width: 120px;
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }
</style>
