<script lang="ts">
  import { onMount } from "svelte";
  import "../app.css";
  import { app } from "$lib/store.svelte";
  import Sidebar from "$lib/Sidebar.svelte";
  import RepoView from "$lib/RepoView.svelte";
  import SettingsDialog from "$lib/SettingsDialog.svelte";
  import Splitter from "$lib/Splitter.svelte";
  import { ui } from "$lib/ui.svelte";
  import { open } from "@tauri-apps/plugin-dialog";

  async function chooseFirstFolder() {
    const picked = await open({ directory: true, multiple: true });
    const list = Array.isArray(picked) ? picked : picked ? [picked] : [];
    if (!list.length || !app.settings) return;
    app.settings.roots = list;
    await app.saveSettings();
    await app.rescan();
  }

  let lastFocusRefresh = 0;

  onMount(() => {
    app.init();
  });

  function onFocus() {
    // Coming back to the app: refresh statuses, at most every 5 s.
    const now = Date.now();
    if (now - lastFocusRefresh < 5000 || !app.repoPaths.length) return;
    lastFocusRefresh = now;
    app.refreshAll().then(() => app.version++);
  }

  function onKey(e: KeyboardEvent) {
    if (e.metaKey && e.key.toLowerCase() === "r") {
      e.preventDefault();
      app.refreshAll().then(() => app.version++);
    }
  }
</script>

<svelte:window onfocus={onFocus} onkeydown={onKey} />

<main>
  {#if !app.diffOpen}
    <Sidebar onsettings={() => app.openSettings("folders")} />
    <Splitter value={ui.layout.sidebarW} min={200} max={560} onchange={(v) => (ui.layout.sidebarW = v)} />
  {/if}
  {#if app.settings && !app.settings.roots.length}
    <div class="empty">
      <div class="welcome">
        <h1>Welcome to RepoDeck</h1>
        <p>Choose the folders that hold your git repositories. RepoDeck scans them and lists every repo it finds.</p>
        <button class="primary" onclick={chooseFirstFolder}>Choose folders…</button>
        <p class="hint">You can change this later in Settings → Folders.</p>
      </div>
    </div>
  {:else if app.selected}
    <RepoView path={app.selected} />
  {:else}
    <div class="empty">
      <div>
        <h1>RepoDeck</h1>
        <p>{app.scanning ? "Scanning for repos…" : `${app.repoPaths.length} repos found. Pick one on the left.`}</p>
      </div>
    </div>
  {/if}
</main>

{#if app.settingsOpen}
  <SettingsDialog
    tab={app.settingsOpen.tab}
    profileId={app.settingsOpen.profileId}
    origin={app.settingsOpen.origin}
    onclose={() => (app.settingsOpen = null)}
  />
{/if}

<div class="toasts">
  {#each app.toasts as t (t.id)}
    <button class="toast {t.kind}" onclick={() => app.dismiss(t.id)}>{t.text}</button>
  {/each}
</div>

<style>
  main {
    display: flex;
    height: 100vh;
  }
  .empty {
    flex: 1;
    display: grid;
    place-items: center;
    color: var(--muted);
    text-align: center;
  }
  .welcome {
    max-width: 420px;
  }
  .welcome p {
    line-height: 1.5;
  }
  .hint {
    font-size: 12px;
  }
  h1 {
    color: var(--fg);
    font-weight: 700;
    margin: 0 0 6px;
  }
  .toasts {
    position: fixed;
    right: 16px;
    bottom: 16px;
    display: flex;
    flex-direction: column;
    gap: 8px;
    z-index: 80;
    max-width: 460px;
  }
  .toast {
    all: unset;
    white-space: pre-wrap;
    word-break: break-word;
    font-size: 12px;
    padding: 10px 12px;
    border-radius: 8px;
    background: var(--menu-bg);
    border: 1px solid var(--line);
    border-left: 4px solid var(--info);
    box-shadow: 0 8px 24px rgba(0, 0, 0, 0.35);
    cursor: pointer;
  }
  .toast.success {
    border-left-color: var(--good);
  }
  .toast.error {
    border-left-color: var(--bad);
  }
</style>
