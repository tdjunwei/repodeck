<script lang="ts">
  import { t } from "./i18n/index.svelte";
  // A new worktree: a second working folder of the same repo, on its own branch.
  import { open } from "@tauri-apps/plugin-dialog";
  import { untrack } from "svelte";
  import { api, errorText } from "./api";
  import { toSlash } from "./platform";
  import BranchPicker from "./BranchPicker.svelte";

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
  const baseLabel = (b: string) => (/^[0-9a-f]{40}$/.test(b) ? t("newTree.commit", { sha: b.slice(0, 7) }) : b);
  const bases = $derived(branches.includes(initialBase) ? branches : [initialBase, ...branches]);
  let folder = $state("");
  let folderEdited = $state(false);
  let busy = $state(false);
  let error = $state<string | null>(null);

  /** A branch as a folder name, letters of any language kept. */
  const folderOf = (b: string) => b.replace(/[^\p{L}\p{M}\p{N}_.-]+/gu, "-");
  const repoName = $derived(path.split("/").pop() ?? "repo");
  const parent = $derived(path.split("/").slice(0, -1).join("/"));
  const branch = $derived(mode === "new" ? name.trim() : existing);
  // default: next to the repo, <repo>.worktrees/<branch>
  $effect(() => {
    const b = branch;
    if (!folderEdited) folder = b ? `${parent}/${repoName}.worktrees/${folderOf(b)}` : "";
  });

  async function browse() {
    const p = await open({ directory: true, multiple: false, defaultPath: parent });
    if (typeof p === "string") {
      folder = `${toSlash(p)}/${folderOf(branch || "worktree")}`;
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
    <h2>{t("newTree.title")}</h2>
    <p class="muted">{t("newTree.intro", { repo: repoName })}</p>
    <div class="seg">
      <button class:on={mode === "new"} onclick={() => (mode = "new")}>{t("newTree.newBranch")}</button>
      <button class:on={mode === "existing"} onclick={() => (mode = "existing")}>{t("newTree.existing")}</button>
    </div>
    {#if mode === "new"}
      <div class="row">
        <label class="field grow"><span>{t("newTree.branchName")}</span><input bind:value={name} placeholder="feature/my-task" /></label>
        <div class="field grow"><span>{t("newTree.from")}</span>
          <BranchPicker bind:value={base} options={bases} show={baseLabel} label={t("newTree.from")} />
        </div>
      </div>
    {:else}
      <div class="field"><span>{t("newTree.branch")}</span>
        <BranchPicker bind:value={existing} options={branches} label={t("newTree.branch")} />
      </div>
    {/if}
    <label class="field">
      <span>{t("newTree.folder")}</span>
      <div class="row">
        <input class="grow" bind:value={folder} oninput={() => (folderEdited = true)} />
        <button onclick={browse}>{t("common.browse")}</button>
      </div>
    </label>
    {#if error}<div class="error">{error}</div>{/if}
    <div class="actions">
      <button onclick={onclose} disabled={busy}>{t("common.cancel")}</button>
      <button class="primary" onclick={create} disabled={busy || !branch || !folder.trim()}>{busy ? t("common.creating") : t("newTree.create")}</button>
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
