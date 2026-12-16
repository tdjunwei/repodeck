<script lang="ts">
  import { t } from "./i18n/index.svelte";
  import { ask } from "./dialog.svelte";
  import { nounOf, refOf, siteOf } from "./site.svelte";
  // Create a pull request (merge request on GitLab); a branch that was never pushed is pushed first.
  import { openUrl } from "@tauri-apps/plugin-opener";
  import { api, errorText, type PullSummary } from "./api";
  import { app } from "./store.svelte";
  import { untrack } from "svelte";
  import { sentNote } from "./aiFormat";
  import BranchPicker from "./BranchPicker.svelte";

  let {
    path,
    branches,
    base: initialBase,
    head: initialHead,
    title: initialTitle = "",
    onclose,
    oncreated,
  }: {
    path: string;
    /** Branch names to offer (without "origin/"). */
    branches: string[];
    base: string;
    head: string;
    title?: string;
    onclose: () => void;
    oncreated: (pr: PullSummary) => void;
  } = $props();

  const strip = (b: string) => b.replace(/^origin\//, "");
  // the dialog starts from these and the user edits freely
  let base = $state(untrack(() => strip(initialBase)));
  let head = $state(untrack(() => strip(initialHead)));
  let title = $state(untrack(() => initialTitle));
  let body = $state("");
  let draft = $state(false);
  let busy = $state(false);
  let error = $state<string | null>(null);
  let aiBusy = $state(false);
  let aiNote = $state<string | null>(null);

  async function aiWrite() {
    if (body.trim() && !(await ask(t("newPull.askReplace")))) return;
    aiBusy = true;
    error = null;
    try {
      const d = await api.aiPrText(path, base, head);
      title = d.title;
      body = d.body;
      aiNote = sentNote(d.sent);
    } catch (e) {
      error = errorText(e);
    } finally {
      aiBusy = false;
    }
  }

  async function create() {
    busy = true;
    error = null;
    try {
      const pr = await api.prCreate(path, base, head, title, body, draft);
      app.toast("success", t("newPull.opened", { noun: nounOf(site), ref: refOf(site, pr.number) }));
      oncreated(pr);
    } catch (e) {
      error = errorText(e);
    } finally {
      busy = false;
    }
  }

  async function inBrowser() {
    try {
      await openUrl(await api.pullRequestUrl(path, `origin/${base}`, `origin/${head}`));
    } catch (e) {
      error = errorText(e);
    }
  }
  const site = $derived(siteOf(path));
</script>

<svelte:window onkeydown={(e) => e.key === "Escape" && !busy && onclose()} />

<div class="overlay" role="presentation" onpointerdown={(e) => e.target === e.currentTarget && !busy && onclose()}>
  <div class="dialog">
    <h2>{t("newPull.title", { noun: nounOf(site) })}</h2>
    <div class="row">
      <div class="field">
        <span>{t("newPull.merge")}</span>
        <BranchPicker bind:value={head} options={branches} label={t("newPull.merge")} />
      </div>
      <span class="arrow">→</span>
      <div class="field">
        <span>{t("newPull.into")}</span>
        <BranchPicker bind:value={base} options={branches} label={t("newPull.into")} />
      </div>
    </div>
    <div class="ai">
      <button onclick={aiWrite} disabled={aiBusy || busy || head === base}>{aiBusy ? t("newPull.writing") : t("newPull.aiWrite")}</button>
      {#if aiNote}<span class="note">{aiNote}</span>{/if}
    </div>
    <label class="field">
      <span>{t("newPull.titleField")}</span>
      <!-- svelte-ignore a11y_autofocus -->
      <input bind:value={title} autofocus />
    </label>
    <label class="field">
      <span>{t("common.description")} <em>{t("common.optional")}</em></span>
      <textarea bind:value={body} rows="7"></textarea>
    </label>
    <label class="check"><input type="checkbox" bind:checked={draft} /> {t("newPull.draft")}</label>
    {#if head === base}<div class="error">{t("newPull.pickTwo")}</div>{/if}
    {#if error}<div class="error">{error}</div>{/if}
    <div class="actions">
      <button class="link" onclick={inBrowser}>{t("newPull.inBrowser")}</button>
      <span class="spacer"></span>
      <button onclick={onclose} disabled={busy}>{t("common.cancel")}</button>
      <button class="primary" onclick={create} disabled={busy || !title.trim() || head === base}>
        {busy ? t("common.creating") : t("newPull.create", { noun: nounOf(site) })}
      </button>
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
    width: 620px;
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
  .row {
    display: flex;
    gap: 10px;
    align-items: flex-end;
  }
  .row .field {
    flex: 1;
    min-width: 0;
  }
  .arrow {
    padding-bottom: 6px;
    color: var(--muted);
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 12px;
    color: var(--muted);
  }
  em {
    font-style: normal;
    opacity: 0.75;
  }
  textarea {
    font: inherit;
    resize: vertical;
  }
  .check {
    display: flex;
    gap: 8px;
    align-items: center;
    font-size: 13px;
  }
  .actions {
    display: flex;
    gap: 8px;
    align-items: center;
  }
  .spacer {
    flex: 1;
  }
  .link {
    all: unset;
    color: var(--accent);
    cursor: pointer;
    font-size: 12px;
  }
  .ai {
    display: flex;
    gap: 10px;
    align-items: center;
  }
  .note {
    font-size: 11px;
    color: var(--muted);
  }
  .error {
    color: var(--bad);
    font-size: 12px;
    white-space: pre-wrap;
  }
</style>
