<script lang="ts">
  import { t } from "./i18n/index.svelte";
  import Rich from "./Rich.svelte";
  import { profileName } from "./names";
  // Settings → AI: which model writes commit messages, PR text and reviews.
  import { api, errorText, type AiStatus } from "./api";
  import { app } from "./store.svelte";

  let status = $state<AiStatus | null>(null);
  let keyFor = $state<"anthropic" | "openai" | null>(null);
  let keyText = $state("");
  let testing = $state(false);
  let testResult = $state<string | null>(null);
  let excludes = $state((app.settings?.aiExcludes ?? []).join("\n"));

  async function refresh() {
    status = await api.aiStatus().catch(() => null);
  }
  refresh();

  async function save(change: () => void) {
    if (!app.settings) return;
    change();
    await app.saveSettings();
    await refresh();
  }

  async function saveKey() {
    if (!keyFor) return;
    try {
      await api.aiSetKey(keyFor, keyText);
      keyText = "";
      keyFor = null;
      await refresh();
    } catch (e) {
      app.toast("error", errorText(e));
    }
  }

  async function removeKey(p: string) {
    try {
      await api.aiSetKey(p, null);
    } catch (e) {
      app.toast("error", errorText(e));
    }
    await refresh();
  }

  async function test() {
    testing = true;
    testResult = null;
    try {
      testResult = t("aiSettings.works", { answer: await api.aiTest() });
    } catch (e) {
      testResult = errorText(e);
    } finally {
      testing = false;
    }
  }

  const off = (id: string) => app.settings?.aiOffProfiles.includes(id) ?? false;
  function toggleProfile(id: string) {
    save(() => {
      const list = app.settings!.aiOffProfiles;
      app.settings!.aiOffProfiles = list.includes(id) ? list.filter((x) => x !== id) : [...list, id];
    });
  }

  const label = $derived<Record<string, string>>({
    claude: t("aiSettings.subscription", { name: "Claude Code" }),
    codex: t("aiSettings.subscription", { name: "Codex" }),
    anthropic: t("aiSettings.apiKey", { name: "Anthropic" }),
    openai: t("aiSettings.apiKey", { name: "OpenAI" }),
  });
</script>

<div class="ai">
  <p class="intro">
    <Rich k="aiSettings.intro" />
  </p>

  <label class="field">
    <span class="label">{t("aiSettings.use")}</span>
    <select
      value={app.settings?.aiProvider ?? "auto"}
      onchange={(e) => save(() => (app.settings!.aiProvider = (e.currentTarget as HTMLSelectElement).value))}
    >
      <option value="auto">{t("aiSettings.auto")}</option>
      <option value="claude">{label.claude}{status?.claude ? "" : ` — ${t("common.notInstalled")}`}</option>
      <option value="codex">{label.codex}{status?.codex ? "" : ` — ${t("common.notInstalled")}`}</option>
      <option value="anthropic">{label.anthropic}{status?.anthropicKey ? "" : ` — ${t("aiSettings.noKey")}`}</option>
      <option value="openai">{label.openai}{status?.openaiKey ? "" : ` — ${t("aiSettings.noKey")}`}</option>
    </select>
    <span class="hint">
      {#if status?.active}{t("aiSettings.using", { name: label[status.active] })}{:else}{t("aiSettings.nothing")}{/if}
    </span>
  </label>

  <label class="field">
    <span class="label">{t("aiSettings.model")} <em>{t("aiSettings.modelHint")}</em></span>
    <input
      value={app.settings?.aiModel ?? ""}
      placeholder={t("aiSettings.modelPlaceholder")}
      onchange={(e) => save(() => (app.settings!.aiModel = (e.currentTarget as HTMLInputElement).value.trim()))}
    />
  </label>

  <div class="field">
    <span class="label">{t("aiSettings.keys")} <em>{t("aiSettings.keysHint")}</em></span>
    {#each ["anthropic", "openai"] as p (p)}
      {@const has = p === "anthropic" ? status?.anthropicKey : status?.openaiKey}
      <div class="row">
        <span class="name">{p === "anthropic" ? "Anthropic" : "OpenAI"}</span>
        <span class="muted">{has ? t("aiSettings.saved") : t("aiSettings.none")}</span>
        <span class="spacer"></span>
        {#if has}<button class="mini" onclick={() => removeKey(p)}>{t("common.remove")}</button>{/if}
        <button class="mini" onclick={() => ((keyFor = p as "anthropic" | "openai"), (keyText = ""))}>{has ? t("aiSettings.replace") : t("aiSettings.add")}</button>
      </div>
    {/each}
    {#if keyFor}
      <div class="row">
        <input type="password" bind:value={keyText} placeholder="{keyFor === 'anthropic' ? 'sk-ant-…' : 'sk-…'}" autocomplete="off" />
        <button class="primary mini" onclick={saveKey} disabled={!keyText.trim()}>{t("common.save")}</button>
        <button class="mini" onclick={() => (keyFor = null)}>{t("common.cancel")}</button>
      </div>
    {/if}
  </div>

  <div class="field">
    <span class="label">{t("aiSettings.perProfile")} <em>{t("aiSettings.perProfileHint")}</em></span>
    {#each app.profiles as p (p.id)}
      <label class="check"><input type="checkbox" checked={!off(p.id)} onchange={() => toggleProfile(p.id)} /> {profileName(p)}</label>
    {/each}
  </div>

  <label class="field">
    <span class="label">{t("aiSettings.never")} <em>{t("aiSettings.neverHint")}</em></span>
    <textarea
      rows="3"
      bind:value={excludes}
      onchange={() => save(() => (app.settings!.aiExcludes = excludes.split("\n").map((x) => x.trim()).filter(Boolean)))}
    ></textarea>
  </label>

  <div class="row">
    <button onclick={test} disabled={testing || !status?.active}>{testing ? t("aiSettings.testing") : t("aiSettings.test")}</button>
    {#if testResult}<span class="muted small">{testResult}</span>{/if}
  </div>
</div>

<style>
  .ai {
    display: flex;
    flex-direction: column;
    gap: 14px;
    max-height: 62vh;
    overflow-y: auto;
    padding-right: 4px;
  }
  .intro {
    margin: 0;
    font-size: 12px;
    color: var(--muted);
    line-height: 1.5;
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
  em {
    font-style: normal;
    opacity: 0.75;
  }
  .hint {
    font-size: 11.5px;
    color: var(--muted);
  }
  .row {
    display: flex;
    gap: 8px;
    align-items: center;
  }
  .row input {
    flex: 1;
  }
  .name {
    width: 80px;
    font-size: 13px;
  }
  .spacer {
    flex: 1;
  }
  .check {
    display: flex;
    gap: 8px;
    align-items: center;
    font-size: 13px;
  }
  textarea {
    font-family: var(--mono);
    font-size: 12px;
  }
  .mini {
    padding: 2px 9px;
    font-size: 12px;
  }
  .muted {
    color: var(--muted);
    font-size: 12px;
  }
  .small {
    font-size: 12px;
  }
</style>
