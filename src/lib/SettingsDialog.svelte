<script lang="ts">
  import CloseButton from "./CloseButton.svelte";
  import { toSlash } from "./platform";
  import { open } from "@tauri-apps/plugin-dialog";
  import { untrack } from "svelte";
  import { app, UI_SCALE_MAX, UI_SCALE_MIN } from "./store.svelte";
  import { api, type Trusted } from "./api";
  import ProfilesPanel from "./ProfilesPanel.svelte";
  import AiPanel from "./AiPanel.svelte";
  import { getVersion } from "@tauri-apps/api/app";

  let version = $state("");
  getVersion().then((v) => (version = v));

  let {
    tab: initialTab = "folders",
    profileId,
    origin,
    onclose,
  }: {
    tab?: "folders" | "profiles" | "ai" | "about";
    profileId?: string;
    origin?: string;
    onclose: () => void;
  } = $props();

  let trusted = $state<Trusted>({ repos: [], folders: [] });
  api.trustList().then((t) => (trusted = t)).catch(() => {});
  async function distrust(path: string) {
    trusted = await api.trustRemove(path);
    app.refreshAll();
  }

  let tab = $state(untrack(() => initialTab));
  let roots = $state<string[]>([...(app.settings?.roots ?? [])]);
  let depth = $state(app.settings?.scanDepth ?? 3);
  let limit = $state(app.settings?.graphLimit ?? 1500);
  let listScope = $state(app.settings?.listScope ?? "all");
  let switchGh = $state(app.settings?.switchGhWithProfile ?? false);
  let remoteAvatars = $state(app.settings?.remoteAvatars ?? true);
  let confirmDiscard = $state(app.settings?.confirmDiscard ?? true);
  let scale = $state(app.settings?.uiScale ?? 1);
  // preview at once; Save keeps it, Cancel puts the old size back
  $effect(() => {
    app.applyScale(scale);
  });
  // five clicks on the version switch the unannounced integrations
  let clicks = 0;
  let clickTimer: ReturnType<typeof setTimeout> | undefined;
  async function versionClick() {
    clicks++;
    clearTimeout(clickTimer);
    clickTimer = setTimeout(() => (clicks = 0), 1500);
    if (clicks < 5 || !app.settings) return;
    clicks = 0;
    app.settings.experimental = !app.settings.experimental;
    await app.saveSettings();
    app.toast("info", app.settings.experimental ? "Experimental integrations on" : "Experimental integrations off");
  }

  function cancel() {
    app.applyScale(app.settings?.uiScale ?? 1);
    onclose();
  }

  async function addRoot() {
    const picked = await open({ directory: true, multiple: false, defaultPath: roots[0] });
    if (typeof picked === "string" && !roots.includes(toSlash(picked))) roots = [...roots, toSlash(picked)];
  }

  async function save() {
    if (!app.settings) return;
    app.settings.roots = roots;
    app.settings.scanDepth = Math.max(1, Math.min(6, depth));
    app.settings.graphLimit = Math.max(100, Math.min(20000, limit));
    app.settings.listScope = listScope;
    app.settings.switchGhWithProfile = switchGh;
    app.settings.remoteAvatars = remoteAvatars;
    app.settings.confirmDiscard = confirmDiscard;
    app.settings.uiScale = scale;
    const added = app.settings.extraRepos;
    app.settings.pinned = app.settings.pinned.filter((p) => added.includes(p) || roots.some((r) => p === r || p.startsWith(r + "/")));
    await app.saveSettings();
    onclose();
    await app.rescan();
  }
</script>

<svelte:window onkeydown={(e) => e.key === "Escape" && cancel()} />

<div class="overlay" role="presentation" onpointerdown={(e) => e.target === e.currentTarget && cancel()}>
  <div class="dialog" class:wide={tab === "profiles"}>
    <div class="top">
      <h2>Settings</h2>
      <div class="tabs">
        <button class:on={tab === "folders"} onclick={() => (tab = "folders")}>Folders</button>
        <button class:on={tab === "profiles"} onclick={() => (tab = "profiles")}>Profiles</button>
        <button class:on={tab === "ai"} onclick={() => (tab = "ai")}>AI</button>
        <button class:on={tab === "about"} onclick={() => (tab = "about")}>About</button>
      </div>
      <CloseButton onclick={cancel} label="Close settings" />
    </div>

    {#if tab === "folders"}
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

      {#if trusted.repos.length || trusted.folders.length}
        <div class="field">
          <div class="label">Trusted to run their own programs and hooks</div>
          {#each [...trusted.folders.map((p) => ({ p, all: true })), ...trusted.repos.map((p) => ({ p, all: false }))] as t (t.p + t.all)}
            <div class="root">
              <span>{t.p}{t.all ? " (everything in it)" : ""}</span>
              <button onclick={() => distrust(t.p)}>Remove</button>
            </div>
          {/each}
        </div>
      {/if}

      <label class="field">
        <span class="label">Scan depth (folder levels below each root)</span>
        <input type="number" min="1" max="6" bind:value={depth} />
      </label>

      <label class="field">
        <span class="label">Text size · {Math.round(scale * 100)}%</span>
        <div class="scale">
          <span class="small-a">A</span>
          <input type="range" min={UI_SCALE_MIN} max={UI_SCALE_MAX} step="0.05" bind:value={scale} />
          <span class="big-a">A</span>
          <button class="mini" onclick={() => (scale = 1)} disabled={scale === 1}>Reset</button>
        </div>
      </label>

      <label class="field">
        <span class="label">Repo list shows</span>
        <select bind:value={listScope}>
          <option value="all">All repos</option>
          <option value="profile">Only the current profile's repos</option>
        </select>
      </label>

      <label class="check">
        <input type="checkbox" bind:checked={switchGh} />
        <span
          >When I switch profile, also switch the <code>gh</code> used in Terminal to that profile's GitHub account
          <em>(the account must be signed in to gh: <code>gh auth login</code>)</em></span
        >
      </label>

      <label class="check">
        <input type="checkbox" bind:checked={remoteAvatars} />
        <span
          >Show authors' pictures from GitHub and Gravatar
          <em>(asks those sites for each author's picture by a hash of the email; off: coloured initials)</em></span
        >
      </label>

      <label class="check">
        <input type="checkbox" bind:checked={confirmDiscard} />
        <span>Ask before discarding changes <em>(all changes or a single file; discarded changes can't be recovered)</em></span>
      </label>

      <label class="field">
        <span class="label">Commits loaded in the graph</span>
        <input type="number" min="100" max="20000" step="100" bind:value={limit} />
      </label>

      <div class="actions">
        <button onclick={cancel}>Cancel</button>
        <button class="primary" onclick={save} disabled={!roots.length}>Save & rescan</button>
      </div>
    {:else if tab === "profiles"}
      <ProfilesPanel initialId={profileId} {origin} />
    {:else if tab === "ai"}
      <AiPanel />
    {:else}
      <div class="about">
        <picture class="logo">
          <source srcset="/logo-dark.png" media="(prefers-color-scheme: dark)" />
          <img src="/logo.png" alt="" width="64" height="64" />
        </picture>
        <div class="ver" role="presentation" onclick={versionClick}>RepoDeck <strong>{version}</strong>{#if app.settings?.experimental}<span class="exp">experimental</span>{/if}</div>
        <p class="label">Updates are checked automatically a few seconds after start.</p>
        <div class="actions start">
          <button onclick={() => app.checkForUpdates(false)} disabled={app.updateState === "checking"}>
            {app.updateState === "checking" ? "Checking…" : "Check for updates"}
          </button>
          {#if app.update}
            <button class="primary" onclick={() => app.installUpdate()}>Install {app.update.version} &amp; restart</button>
          {/if}
        </div>
        {#if app.updateMessage}<p class="label">{app.updateMessage}</p>{/if}
      </div>
    {/if}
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
    max-width: calc(100vw - 40px);
    background: var(--panel);
    border: 1px solid var(--line);
    border-radius: 12px;
    padding: 20px;
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  .dialog.wide {
    width: 820px;
  }
  .top {
    display: flex;
    align-items: center;
    gap: 16px;
  }
  h2 {
    margin: 0;
    font-size: 16px;
  }
  .tabs {
    display: flex;
    gap: 4px;
    background: var(--bg);
    padding: 3px;
    border-radius: 8px;
  }
  .tabs button {
    border: none;
    background: transparent;
    padding: 4px 14px;
  }
  .tabs button.on {
    background: var(--selected);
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
  .actions.start {
    justify-content: flex-start;
  }
  .about {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .ver {
    font-size: 15px;
  }
  .logo img {
    display: block;
    width: 64px;
    height: 64px;
  }
  .check {
    display: flex;
    gap: 8px;
    align-items: flex-start;
    font-size: 13px;
    line-height: 1.5;
  }
  .check em {
    font-style: normal;
    color: var(--muted);
  }
  .scale {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .scale input {
    flex: 1;
  }
  .small-a {
    font-size: 11px;
  }
  .big-a {
    font-size: 17px;
  }
  .mini {
    padding: 2px 9px;
    font-size: 12px;
  }
  .exp {
    margin-left: 8px;
    font-size: 11px;
    padding: 1px 7px;
    border-radius: 6px;
    background: color-mix(in srgb, #9b7bff 30%, transparent);
  }
</style>
