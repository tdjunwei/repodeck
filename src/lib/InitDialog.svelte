<script lang="ts">
  import { t } from "./i18n/index.svelte";
  import Rich from "./Rich.svelte";
  import { profileName } from "./names";
  import CloseButton from "./CloseButton.svelte";
  import { toSlash } from "./platform";
  import { open } from "@tauri-apps/plugin-dialog";
  import { api, errorText } from "./api";
  import { app } from "./store.svelte";
  import Icon from "./Icon.svelte";

  let { onclose }: { onclose: () => void } = $props();

  let parent = $state(app.settings?.roots[0] ?? "");
  let name = $state("");
  let busy = $state(false);
  let error = $state<string | null>(null);

  const dest = $derived(parent && name ? `${parent.replace(/\/+$/, "")}/${name}` : "");
  const profile = $derived(dest ? app.profileForPath(dest) : undefined);

  async function browse() {
    const p = await open({ directory: true, multiple: false, defaultPath: parent || undefined });
    if (typeof p === "string") parent = toSlash(p);
  }

  async function create() {
    if (name.includes("/")) {
      error = t("init.noSlash");
      return;
    }
    busy = true;
    error = null;
    try {
      const path = await api.initRepo(dest);
      app.toast("success", t("init.done", { name }));
      onclose();
      await app.addRepo(path);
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
    <div class="top">
      <h2>{t("init.title")}</h2>
      <CloseButton onclick={onclose} disabled={busy} />
    </div>
    <label class="field">
      <span>{t("init.parent")}</span>
      <div class="row">
        <input bind:value={parent} placeholder="/path/to/folder" />
        <button onclick={browse}>{t("common.browse")}</button>
      </div>
    </label>
    <label class="field">
      <span>{t("init.name")}</span>
      <input bind:value={name} placeholder="my-project" />
    </label>
    {#if dest}
      <div class="preview">
        <div><Icon name="folder" /> <code>{dest}</code> <span class="muted">· {t("init.branch")}</span></div>
        {#if profile}
          <div class="muted">
            <Rich k="common.commitsHere" args={{ profile: profileName(profile), name: profile.userName ?? "?", email: profile.userEmail ?? "?" }} />
          </div>
        {/if}
      </div>
    {/if}
    {#if error}<div class="error">{error}</div>{/if}
    <div class="actions">
      <button onclick={onclose} disabled={busy}>{t("common.cancel")}</button>
      <button class="primary" onclick={create} disabled={busy || !dest}>{busy ? t("common.creating") : t("common.create")}</button>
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
    width: 520px;
    max-width: calc(100vw - 40px);
    background: var(--panel);
    border: 1px solid var(--line);
    border-radius: 12px;
    padding: 18px;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
  .top {
    display: flex;
    align-items: center;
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
  .field > span {
    font-size: 12px;
    color: var(--muted);
  }
  .row {
    display: flex;
    gap: 8px;
  }
  .row input {
    flex: 1;
  }
  .preview {
    padding: 10px 12px;
    border-radius: 8px;
    background: var(--bg);
    border: 1px solid var(--line);
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 12.5px;
  }
  .muted {
    color: var(--muted);
  }
  .error {
    color: var(--bad);
    white-space: pre-wrap;
    font-size: 12px;
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }
  code {
    font-family: var(--mono);
  }
</style>
