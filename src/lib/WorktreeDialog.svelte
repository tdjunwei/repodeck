<script lang="ts">
  // A new worktree: a second working folder of the same repo, on its own branch.
  import { open } from "@tauri-apps/plugin-dialog";
  import { untrack } from "svelte";
  import { api, errorText } from "./api";
  import { toSlash } from "./platform";

  let {
    path,
    branches,
    base: initialBase,
    onclose,
    ondone,
  }: { path: string; branches: string[]; base: string; onclose: () => void; ondone: (dir: string) => void } = $props();

  let mode = $state<"new" | "existing">("new");
  let name = $state("");
  let existing = $state(untrack(() => branches.find((b) => b !== initialBase) ?? branches[0] ?? ""));
  let base = $state(untrack(() => initialBase));
  // a commit (from the graph's menu) is offered alongside the branches
  const baseLabel = (b: string) => (/^[0-9a-f]{40}$/.test(b) ? `commit ${b.slice(0, 7)}` : b);
  const bases = $derived(branches.includes(initialBase) ? branches : [initialBase, ...branches]);
  let folder = $state("");
  let folderEdited = $state(false);
  let busy = $state(false);
  let error = $state<string | null>(null);

  const repoName = $derived(path.split("/").pop() ?? "repo");
  const parent = $derived(path.split("/").slice(0, -1).join("/"));
  const branch = $derived(mode === "new" ? name.trim() : existing);
  // default: next to the repo, <repo>.worktrees/<branch>
  $effect(() => {
    const b = branch;
    if (!folderEdited) folder = b ? `${parent}/${repoName}.worktrees/${b.replace(/[^\w.-]+/g, "-")}` : "";
  });

  async function browse() {
    const p = await open({ directory: true, multiple: false, defaultPath: parent });
    if (typeof p === "string") {
      folder = `${toSlash(p)}/${(branch || "worktree").replace(/[^\w.-]+/g, "-")}`;
      folderEdited = true;
    }
  }

  async function create() {
    busy = true;
    error = null;
    try {
      await api.worktreeAdd(path, folder, branch, mode === "new", base);
      ondone(folder);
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
    <h2>New worktree</h2>
    <p class="muted">A second folder of {repoName} checked out on another branch, so you (or an agent) can work there without touching this one.</p>
    <div class="seg">
      <button class:on={mode === "new"} onclick={() => (mode = "new")}>New branch</button>
      <button class:on={mode === "existing"} onclick={() => (mode = "existing")}>Existing branch</button>
    </div>
    {#if mode === "new"}
      <div class="row">
        <label class="field grow"><span>Branch name</span><input bind:value={name} placeholder="feature/my-task" /></label>
        <label class="field"><span>from</span>
          <select bind:value={base}>{#each bases as b (b)}<option value={b}>{baseLabel(b)}</option>{/each}</select></label
        >
      </div>
    {:else}
      <label class="field"><span>Branch</span>
        <select bind:value={existing}>{#each branches as b (b)}<option value={b}>{b}</option>{/each}</select></label
      >
    {/if}
    <label class="field">
      <span>Folder</span>
      <div class="row">
        <input class="grow" bind:value={folder} oninput={() => (folderEdited = true)} />
        <button onclick={browse}>Browse…</button>
      </div>
    </label>
    {#if error}<div class="error">{error}</div>{/if}
    <div class="actions">
      <button onclick={onclose} disabled={busy}>Cancel</button>
      <button class="primary" onclick={create} disabled={busy || !branch || !folder.trim()}>{busy ? "Creating…" : "Create worktree"}</button>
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
    width: 560px;
    max-width: calc(100vw - 40px);
    background: var(--panel);
    border: 1px solid var(--line);
    border-radius: 12px;
    padding: 18px 20px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  h2 {
    margin: 0;
    font-size: 17px;
  }
  .muted {
    margin: 0;
    font-size: 12px;
    color: var(--muted);
    line-height: 1.5;
  }
  .seg {
    display: flex;
    gap: 4px;
  }
  .seg button.on {
    background: color-mix(in srgb, var(--accent) 30%, transparent);
    border-color: var(--accent);
  }
  .row {
    display: flex;
    gap: 8px;
    align-items: flex-end;
  }
  .grow {
    flex: 1;
    min-width: 0;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 12px;
    color: var(--muted);
  }
  .error {
    color: var(--bad);
    font-size: 12px;
    white-space: pre-wrap;
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }
</style>
