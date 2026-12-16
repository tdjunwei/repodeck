<script lang="ts">
  import { t } from "./i18n/index.svelte";
  import Rich from "./Rich.svelte";
  import CloseButton from "./CloseButton.svelte";
  import { toSlash } from "./platform";
  import { open } from "@tauri-apps/plugin-dialog";
  import { untrack } from "svelte";
  import { cubicOut } from "svelte/easing";
  import { app, UI_SCALE_MAX, UI_SCALE_MIN } from "./store.svelte";
  import { api, type Trusted } from "./api";
  import ProfilesPanel from "./ProfilesPanel.svelte";
  import AiPanel from "./AiPanel.svelte";
  import { getVersion } from "@tauri-apps/api/app";
  import { LOCALE_NAMES, LOCALES, type LanguageSetting } from "./i18n/locale";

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

  const TABS = ["folders", "profiles", "ai", "about"] as const;
  const tabName = { folders: () => t("settings.folders"), profiles: () => t("settings.profiles"), ai: () => t("settings.ai"), about: () => t("settings.about") };
  let tab = $state(untrack(() => initialTab));
  let way = $state(1); // 1: to a tab on the right, -1: to the left
  function show(next: typeof tab) {
    way = TABS.indexOf(next) < TABS.indexOf(tab) ? -1 : 1;
    tab = next;
  }
  /** Tabs change sideways: the new one comes from the side it is on, the old one leaves at the other. */
  function glide(_: Element, { from, duration }: { from: number; duration: number }) {
    const still = matchMedia("(prefers-reduced-motion: reduce)").matches;
    return { duration: still ? 0 : duration, easing: cubicOut, css: (k: number, u: number) => `opacity: ${k}; transform: translateX(${u * from}px)` };
  }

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
    app.toast("info", app.settings.experimental ? t("settings.experimentalOn") : t("settings.experimentalOff"));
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
  <div class="dialog">
    <div class="top">
      <h2>{t("common.settings")}</h2>
      <div class="tabs" style:--at={TABS.indexOf(tab)}>
        {#each TABS as name (name)}
          <button class:on={tab === name} onclick={() => show(name)}>{tabName[name]()}</button>
        {/each}
      </div>
      <CloseButton onclick={cancel} label={t("settings.close")} />
    </div>

    <div class="body">
      {#key tab}
        <div class="pane" in:glide={{ from: 36 * way, duration: 260 }} out:glide={{ from: -36 * way, duration: 140 }}>
          <div class="scroll">
          {#if tab === "folders"}
            <div class="field">
              <div class="label">{t("settings.roots")}</div>
              {#each roots as r, i (r)}
                <div class="root">
                  <span>{r}</span>
                  <button onclick={() => (roots = roots.filter((_, k) => k !== i))}>{t("common.remove")}</button>
                </div>
              {/each}
              <button onclick={addRoot}>+ {t("common.addFolder")}</button>
            </div>

            {#if trusted.repos.length || trusted.folders.length}
              <div class="field">
                <div class="label">{t("settings.trusted")}</div>
                {#each [...trusted.folders.map((p) => ({ p, all: true })), ...trusted.repos.map((p) => ({ p, all: false }))] as place (place.p + place.all)}
                  <div class="root">
                    <span>{place.p}{place.all ? ` ${t("settings.everything")}` : ""}</span>
                    <button onclick={() => distrust(place.p)}>{t("common.remove")}</button>
                  </div>
                {/each}
              </div>
            {/if}

            <label class="field">
              <span class="label">{t("settings.depth")}</span>
              <input type="number" min="1" max="6" bind:value={depth} />
            </label>

            <label class="field">
              <span class="label">{t("settings.textSize")} · {Math.round(scale * 100)}%</span>
              <div class="scale">
                <span class="small-a">A</span>
                <input type="range" min={UI_SCALE_MIN} max={UI_SCALE_MAX} step="0.05" bind:value={scale} />
                <span class="big-a">A</span>
                <button class="mini" onclick={() => (scale = 1)} disabled={scale === 1}>{t("settings.reset")}</button>
              </div>
            </label>

            <label class="field">
              <span class="label">{t("settings.language")}</span>
              <select value={app.settings?.language ?? "system"} onchange={(e) => app.setLanguage(e.currentTarget.value as LanguageSetting)}>
                <option value="system">{t("settings.systemLanguage")}</option>
                {#each LOCALES as l (l)}<option value={l} lang={l}>{LOCALE_NAMES[l]}</option>{/each}
              </select>
            </label>

            <label class="field">
              <span class="label">{t("settings.listShows")}</span>
              <select bind:value={listScope}>
                <option value="all">{t("settings.listAll")}</option>
                <option value="profile">{t("settings.listProfile")}</option>
              </select>
            </label>

            <label class="check">
              <input type="checkbox" bind:checked={switchGh} />
              <span><Rich k="settings.switchGh" /></span>
            </label>

            <label class="check">
              <input type="checkbox" bind:checked={remoteAvatars} />
              <span><Rich k="settings.avatars" /></span>
            </label>

            <label class="check">
              <input type="checkbox" bind:checked={confirmDiscard} />
              <span><Rich k="settings.confirmDiscard" /></span>
            </label>

            <label class="field">
              <span class="label">{t("settings.graphLimit")}</span>
              <input type="number" min="100" max="20000" step="100" bind:value={limit} />
            </label>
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
              <div class="ver" role="presentation" onclick={versionClick}>RepoDeck <strong>{version}</strong>{#if app.settings?.experimental}<span class="exp">{t("settings.experimental")}</span>{/if}</div>
              <p class="label">{t("settings.updatesAuto")}</p>
              <div class="actions">
                <button onclick={() => app.checkForUpdates(false)} disabled={app.updateState === "checking"}>
                  {app.updateState === "checking" ? t("common.checking") : t("settings.checkUpdates")}
                </button>
                {#if app.update}
                  {#if app.update.notes}<button onclick={() => (app.notesOpen = true)}>{t("main.whatsNew")}</button>{/if}
                  <button class="primary" onclick={() => app.installUpdate()} disabled={app.updateState === "downloading"}>{t("settings.install", { version: app.update.version })}</button>
                {/if}
              </div>
              {#if app.updateMessage}<p class="label">{app.updateMessage()}</p>{/if}
            </div>
          {/if}
          </div>
          {#if tab === "folders"}
          <div class="actions foot">
            <button onclick={cancel}>{t("common.cancel")}</button>
            <button class="primary" onclick={save} disabled={!roots.length}>{t("settings.save")}</button>
          </div>
          {/if}
        </div>
      {/key}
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
  /* one size for every tab, so nothing moves away from the pointer */
  .dialog {
    width: 820px;
    height: 700px;
    max-width: calc(100vw - 40px);
    max-height: calc(100vh - 40px);
    overflow: hidden;
    background: var(--panel);
    border: 1px solid var(--line);
    border-radius: 12px;
    display: flex;
    flex-direction: column;
    animation: open 0.2s cubic-bezier(0.2, 0.9, 0.3, 1) backwards;
  }
  @keyframes open {
    from {
      opacity: 0;
      transform: translateY(8px) scale(0.97);
    }
  }
  .top {
    flex: none;
    display: flex;
    align-items: center;
    gap: 16px;
    padding: 20px 20px 16px;
  }
  .body {
    position: relative;
    flex: 1;
    min-height: 0;
    overflow: hidden;
  }
  .pane {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
  }
  .scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 0 20px 20px;
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  .scroll > :global(:not(.panel)) {
    flex-shrink: 0;
  }
  .foot {
    flex: none;
    padding: 12px 20px;
    border-top: 1px solid var(--line);
  }
  h2 {
    margin: 0;
    font-size: 16px;
  }
  .tabs {
    --gap: 4px;
    position: relative;
    display: grid;
    grid-auto-flow: column;
    grid-auto-columns: 1fr;
    gap: var(--gap);
    background: var(--bg);
    padding: 3px;
    border-radius: 8px;
  }
  /* the mark behind the open tab; the tabs are equally wide, so its place needs no measuring */
  .tabs::before {
    content: "";
    position: absolute;
    top: 3px;
    bottom: 3px;
    left: 3px;
    width: calc((100% - 6px - 3 * var(--gap)) / 4);
    border-radius: 6px;
    background: var(--selected);
    transform: translateX(calc(var(--at) * (100% + var(--gap))));
    transition: transform 0.32s cubic-bezier(0.3, 1.12, 0.5, 1);
  }
  .tabs button {
    position: relative;
    border: none;
    background: transparent;
    padding: 4px 14px;
    white-space: nowrap;
    color: var(--muted);
    transition: color 0.2s;
  }
  .tabs button.on,
  .tabs button:hover {
    color: inherit;
  }
  @media (prefers-reduced-motion: reduce) {
    .dialog {
      animation: none;
    }
    .tabs::before,
    .tabs button {
      transition: none;
    }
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
  .root span {
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .root button {
    flex: none;
  }
  input[type="number"] {
    width: 120px;
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }
  .about {
    margin: auto;
    display: flex;
    flex-direction: column;
    align-items: center;
    text-align: center;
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
