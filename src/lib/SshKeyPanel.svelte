<script lang="ts">
  import { t, backendText } from "./i18n/index.svelte";
  import Rich from "./Rich.svelte";
  import { ask } from "./dialog.svelte";
  // SSH key of one connected account (GitHub / GitLab): generate, use an existing one, add it to the account.
  import { open } from "@tauri-apps/plugin-dialog";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import { api, errorText, type Connection, type SshInfo } from "./api";
  import { app } from "./store.svelte";
  import { toSlash } from "./platform";

  let { conn, isDefault }: { conn: Connection; isDefault: boolean } = $props();

  let info = $state<SshInfo | null>(null);
  let openPanel = $state(false);
  let title = $state("");
  let terminal = $state(true);
  let busy = $state<string | null>(null);
  let note = $state<string | null>(null);
  const service = $derived(conn.provider === "gitlab" ? "GitLab" : "GitHub");

  async function load() {
    info = await api.sshInfo(conn.id).catch(() => null);
  }
  $effect(() => {
    void conn.sshKey;
    load();
  });

  async function act(label: string, f: () => Promise<unknown>) {
    busy = label;
    note = null;
    try {
      await f();
      await app.loadConnections();
      await load();
    } catch (e) {
      note = errorText(e);
    } finally {
      busy = null;
    }
  }

  async function addToAccount() {
    busy = "add";
    note = null;
    try {
      const r = await api.sshAddToAccount(conn.id, title);
      note = backendText(r.message);
      if (!r.added) {
        await navigator.clipboard.writeText(r.publicKey).catch(() => {});
        await openUrl(r.manualUrl);
      }
    } catch (e) {
      note = errorText(e);
    } finally {
      busy = null;
    }
  }

  async function generate() {
    await act("generate", () => api.sshUse(conn.id, null, title, terminal && !isDefault));
    if (!note) await addToAccount();
    openPanel = false;
  }

  async function browse(kind: "private" | "public") {
    const p = await open({
      multiple: false,
      defaultPath: undefined,
      filters: kind === "public" ? [{ name: t("ssh.publicKey"), extensions: ["pub"] }] : undefined,
      title: kind === "public" ? t("ssh.choosePublic") : t("ssh.choosePrivate"),
    });
    if (typeof p !== "string") return;
    await act("browse", () => api.sshUse(conn.id, toSlash(p), "", terminal && !isDefault));
    if (!note) openPanel = false;
  }

  async function remove() {
    if (!(await ask(t("ssh.askStop", { user: conn.username })))) return;
    await act("remove", () => api.sshRemove(conn.id));
  }

  async function copy() {
    if (info?.publicKey) {
      await navigator.clipboard.writeText(info.publicKey);
      note = t("ssh.copied");
    }
  }
</script>

<div class="ssh">
  <div class="line">
    <span class="label">{t("ssh.title")}</span>
    {#if info?.key}
      <span class="fp" title={info.key}>{info.fingerprint ?? t("ssh.unreadable")}</span>
      <span class="spacer"></span>
      <button class="mini" onclick={copy} disabled={!!busy}>{t("ssh.copy")}</button>
      <button class="mini" onclick={addToAccount} disabled={!!busy}>{busy === "add" ? t("ssh.adding") : t("ssh.addTo", { service })}</button>
      <button class="mini" onclick={() => (openPanel = !openPanel)} disabled={!!busy}>{t("ssh.change")}</button>
      <button class="mini danger" onclick={remove} disabled={!!busy}>{t("common.remove")}</button>
    {:else}
      <span class="muted">{t("ssh.none")}</span>
      <span class="spacer"></span>
      <button class="mini" onclick={() => (openPanel = !openPanel)}>{t("ssh.setUp")}</button>
    {/if}
  </div>
  {#if info?.key}
    <div class="path" title={info.key}>{info.key}{info.terminal ? ` · ${t("ssh.terminalToo")}` : ""}</div>
  {/if}
  {#if openPanel}
    <div class="panel">
      <label class="field">
        <span>{t("ssh.generate")}</span>
        <input bind:value={title} placeholder={t("ssh.titlePlaceholder")} />
      </label>
      <button class="gen" onclick={generate} disabled={!!busy}>{busy === "generate" ? t("ssh.generating") : t("ssh.generateAndAdd", { service })}</button>
      <div class="or">{t("ssh.or")}</div>
      <div class="row">
        <button class="browse" onclick={() => browse("private")} disabled={!!busy}><Rich k="ssh.browsePrivate" /></button>
        <button class="browse" onclick={() => browse("public")} disabled={!!busy}><Rich k="ssh.browsePublic" /></button>
      </div>
      {#if !isDefault}
        <label class="check"
          ><input type="checkbox" bind:checked={terminal} /> <span><Rich k="ssh.alsoTerminal" /></span></label
        >
      {/if}
      <div class="muted small">
        {t("ssh.newKeys", { file: `repodeck_${conn.host}_${conn.username}` })}
      </div>
    </div>
  {/if}
  {#if note}<div class="note">{note}</div>{/if}
</div>

<style>
  .ssh {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 6px 0 2px 38px;
    min-width: 0;
  }
  .line {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
    min-width: 0;
  }
  .label {
    font-size: 12px;
    font-weight: 600;
  }
  .fp {
    font-family: var(--mono);
    font-size: 11.5px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    min-width: 0;
    max-width: 100%;
  }
  .path {
    font-family: var(--mono);
    font-size: 11px;
    color: var(--muted);
    overflow-wrap: anywhere;
  }
  .spacer {
    flex: 1;
  }
  .mini {
    padding: 2px 8px;
    font-size: 11.5px;
  }
  .danger {
    color: var(--bad);
  }
  .panel {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 10px;
    border-radius: 8px;
    background: var(--bg);
    border: 1px solid var(--line);
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 12px;
    color: var(--muted);
  }
  .gen {
    align-self: flex-start;
    border-color: color-mix(in srgb, var(--good) 60%, transparent);
    background: color-mix(in srgb, var(--good) 15%, transparent);
    white-space: normal;
  }
  .or {
    font-size: 11.5px;
    color: var(--muted);
  }
  .row {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
  }
  .browse {
    border-color: color-mix(in srgb, var(--accent) 55%, transparent);
    background: color-mix(in srgb, var(--accent) 12%, transparent);
  }
  .check {
    display: flex;
    gap: 6px;
    align-items: baseline;
    flex-wrap: wrap;
    font-size: 12px;
  }
  .check input {
    margin: 0;
  }
  .muted {
    color: var(--muted);
    font-size: 12px;
  }
  .small {
    font-size: 11.5px;
    line-height: 1.45;
  }
  .note {
    font-size: 12px;
    color: var(--accent);
    white-space: pre-wrap;
  }
</style>
