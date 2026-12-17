<script lang="ts">
  import { t } from "#lib/i18n/index.svelte.ts";
  import Rich from "#lib/Rich.svelte";
  import { onMount } from "svelte";
  import "../app.css";
  import { app } from "#lib/store.svelte.ts";
  import { api, isUntrusted } from "#lib/api.ts";
  import Sidebar from "#lib/Sidebar.svelte";
  import RepoView from "#lib/RepoView.svelte";
  import SettingsDialog from "#lib/SettingsDialog.svelte";
  import DivergedDialog from "#lib/DivergedDialog.svelte";
  import TrustQuestion from "#lib/TrustQuestion.svelte";
  import ConfirmDialog from "#lib/ConfirmDialog.svelte";
  import UpdateNotes from "#lib/UpdateNotes.svelte";
  import { asking } from "#lib/dialog.svelte.ts";
  import Splitter from "#lib/Splitter.svelte";
  import { ui } from "#lib/ui.svelte.ts";
  import { open } from "@tauri-apps/plugin-dialog";
  import { isWindows, toSlash } from "#lib/platform.ts";
  import { listen } from "@tauri-apps/api/event";

  async function chooseFirstFolder() {
    const picked = await open({ directory: true, multiple: true });
    const list = (Array.isArray(picked) ? picked : picked ? [picked] : []).map((p: string) => toSlash(p));
    if (!list.length || !app.settings) return;
    app.settings.roots = list;
    await app.saveSettings();
    await app.rescan();
  }

  // for the styles that differ there
  document.documentElement.classList.toggle("windows", isWindows);

  // Esc in an open dropdown closes the list only, not the window it is in. (On macOS the system's menu has the key.)
  const styledLists = isWindows && CSS.supports("selector(select:open)");
  function onKeyFirst(e: KeyboardEvent) {
    if (styledLists && e.key === "Escape" && document.querySelector("select:open")) e.stopPropagation();
  }

  let lastFocusRefresh = 0;

  onMount(() => {
    app.init();
    // look for a new version shortly after start, quietly
    setTimeout(() => app.checkForUpdates(true), 5000);
    const offCheck = listen("layout-check", () => import("#lib/layoutCheck.ts").then((m) => m.reportLayout()));
    // app menu (macOS): Settings… and Check for Updates…
    const off = listen<string>("menu", (e) => {
      if (e.payload === "settings") app.openSettings("folders");
      if (e.payload === "refresh") refresh();
      if (e.payload === "find") find();
      if (e.payload === "updates") {
        app.openSettings("about");
        app.checkForUpdates(false);
      }
    });
    // the open repo is watched: files changed -> its status; refs changed -> history too
    const offWatch = listen<{ path: string; refs: boolean }>("repo-changed", async (e) => {
      if (e.payload.path !== app.selected) return;
      await app.refreshOne(e.payload.path);
      if (e.payload.refs) app.version++;
    });
    return () => {
      off.then((f) => f());
      offCheck.then((f) => f());
      offWatch.then((f) => f());
    };
  });

  const watched = $derived(app.selected && !isUntrusted(app.statuses[app.selected]?.error) ? app.selected : null);
  $effect(() => {
    const p = watched;
    if (!p) return;
    // It wasn't watched until now: read what changed meanwhile, once nothing more can be missed.
    api
      .watchRepo(p)
      .catch(() => {}) // without a watch, focus and Refresh still update
      .then(() => {
        if (p === app.selected) return app.refreshOne(p);
      });
  });

  function onFocus() {
    // Coming back to the app: the open repo first (one status, ~50 ms), so its
    // changes show at once; then every repo quietly, at most every 5 s.
    if (app.selected) app.refreshOne(app.selected);
    const now = Date.now();
    if (now - lastFocusRefresh < 5000 || !app.settings) return;
    lastFocusRefresh = now;
    app.refreshAll().then(() => app.version++);
  }

  // the macOS menu and the key handler can both see ⌘R / ⌘F: act once
  let lastShortcut = { kind: "", at: 0 };
  function once(kind: string) {
    const now = Date.now();
    if (lastShortcut.kind === kind && now - lastShortcut.at < 400) return false;
    lastShortcut = { kind, at: now };
    return true;
  }
  function refresh() {
    if (once("refresh")) app.refresh();
  }
  function find() {
    if (!once("find")) return;
    ui.findTick++;
  }

  function onKey(e: KeyboardEvent) {
    // ⌘\ / Ctrl+\ folds the repo list
    if ((e.metaKey || e.ctrlKey) && e.key === "\\") {
      e.preventDefault();
      ui.toggleRail();
      return;
    }
    // Ctrl+, on Windows (macOS gets ⌘, from the menu bar)
    if (e.ctrlKey && !e.metaKey && e.key === ",") {
      e.preventDefault();
      app.openSettings("folders");
      return;
    }
    // F5, ⌘R / Ctrl+R: refresh (not a page reload, which would lose the app's state)
    if (e.key === "F5" || ((e.metaKey || e.ctrlKey) && !e.shiftKey && e.key.toLowerCase() === "r")) {
      e.preventDefault();
      refresh();
      return;
    }
    // ⌘F / Ctrl+F: search the open repo's history
    if ((e.metaKey || e.ctrlKey) && !e.shiftKey && e.key.toLowerCase() === "f") {
      e.preventDefault();
      find();
    }
  }
</script>

<svelte:window onfocus={onFocus} onkeydowncapture={onKeyFirst} onkeydown={onKey} bind:innerWidth={ui.width} />

<main>
  {#if !app.diffOpen}
    <Sidebar onsettings={() => app.openSettings("folders")} />
    {#if !ui.railShown}<Splitter value={ui.layout.sidebarW} min={200} max={560} onchange={(v) => (ui.layout.sidebarW = v)} />{/if}
  {/if}
  {#if app.settings && !app.settings.roots.length}
    <div class="empty">
      <div class="welcome">
        <h1>{t("main.welcome")}</h1>
        <p>{t("main.welcomeText")}</p>
        <button class="primary" onclick={chooseFirstFolder}>{t("main.choose")}</button>
        <p class="hint">{t("main.changeLater")}</p>
      </div>
    </div>
  {:else if app.selected}
    <!-- a view per repo: whatever one is still waiting for can never show up in, or act on, another -->
    {#key app.selected}
      {#if isUntrusted(app.statuses[app.selected]?.error)}
        {@const path = app.selected}
        <div class="empty">
          <TrustQuestion {path} view={true} onanswer={() => app.refreshOne(path)} />
        </div>
      {:else if app.statuses[app.selected]}
        <RepoView path={app.selected} />
      {/if}
    {/key}
  {:else}
    <div class="empty">
      <div>
        <h1>RepoDeck</h1>
        <p>{app.scanning ? t("main.scanning") : t("main.found", { n: app.repoPaths.length })}</p>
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

{#if app.trustAsk}
  {@const ask = app.trustAsk}
  <div class="overlay" role="presentation" onpointerdown={(e) => e.target === e.currentTarget && ask.answer(false)}>
    <div class="dialog" role="dialog" aria-modal="true">
      <TrustQuestion path={ask.path} view={false} onanswer={ask.answer} />
    </div>
  </div>
{/if}

{#if app.diverged}
  <DivergedDialog {...app.diverged} onclose={() => (app.diverged = null)} />
{/if}

{#if asking.now}
  {#key asking.now}<ConfirmDialog question={asking.now} />{/key}
{/if}

{#if app.update}
  <div class="update">
    <div>
      <Rich k="main.available" args={{ version: app.update.version }} />
      {#if app.updateState === "downloading"}<span class="muted">{t("main.downloading", { percent: app.updateProgress })}</span>{/if}
      {#if app.updateState === "error" && app.updateMessage}<div class="err">{app.updateMessage()}</div>{/if}
    </div>
    {#if app.update.notes}<button onclick={() => (app.notesOpen = true)}>{t("main.whatsNew")}</button>{/if}
    <button class="primary" onclick={() => app.installUpdate()} disabled={app.updateState === "downloading"}>
      {t("main.install")}
    </button>
    <button onclick={() => (app.update = null)} title={t("main.later")}>{t("main.later")}</button>
  </div>
{/if}

{#if app.notesOpen && app.update?.notes}
  <UpdateNotes
    version={app.update.version}
    notes={app.update.notes}
    oninstall={() => {
      app.notesOpen = false;
      if (app.updateState !== "downloading") void app.installUpdate();
    }}
    onclose={() => (app.notesOpen = false)}
  />
{/if}

<div class="toasts">
  {#each app.toasts as t (t.id)}
    <button class="toast {t.kind}" onclick={() => app.dismiss(t.id)}>{t.text}</button>
  {/each}
</div>

<style>
  .overlay {
    position: fixed;
    inset: 0;
    z-index: 70;
    display: grid;
    place-items: center;
    background: rgba(0, 0, 0, 0.45);
  }
  .dialog {
    max-width: calc(100vw - 40px);
    max-height: calc(100vh - 40px);
    overflow-y: auto;
    padding: 18px 20px;
    border: 1px solid var(--line);
    border-radius: 12px;
    background: var(--panel);
  }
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
  .update {
    position: fixed;
    left: 50%;
    transform: translateX(-50%);
    bottom: 18px;
    z-index: 85;
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 10px 12px 10px 16px;
    border-radius: 10px;
    background: var(--menu-bg);
    border: 1px solid var(--accent);
    box-shadow: 0 10px 30px rgba(0, 0, 0, 0.45);
    font-size: 13px;
  }
  .update .muted {
    color: var(--muted);
    margin-left: 6px;
  }
  .update .err {
    color: var(--bad);
    font-size: 12px;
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
