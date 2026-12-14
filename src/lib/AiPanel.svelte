<script lang="ts">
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
      testResult = `Works · ${await api.aiTest()}`;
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

  const label: Record<string, string> = {
    claude: "Claude Code (your subscription)",
    codex: "Codex (your subscription)",
    anthropic: "Anthropic API key",
    openai: "OpenAI API key",
  };
</script>

<div class="ai">
  <p class="intro">
    AI writes commit messages and pull request text, and reviews staged changes or a pull request. It only suggests:
    nothing is committed, pushed or posted until you press the button. Files such as <code>.env</code>, keys and
    certificates are never sent.
  </p>

  <label class="field">
    <span class="label">Use</span>
    <select
      value={app.settings?.aiProvider ?? "auto"}
      onchange={(e) => save(() => (app.settings!.aiProvider = (e.currentTarget as HTMLSelectElement).value))}
    >
      <option value="auto">Automatic (first available below)</option>
      <option value="claude">{label.claude}{status?.claude ? "" : " — not installed"}</option>
      <option value="codex">{label.codex}{status?.codex ? "" : " — not installed"}</option>
      <option value="anthropic">{label.anthropic}{status?.anthropicKey ? "" : " — no key"}</option>
      <option value="openai">{label.openai}{status?.openaiKey ? "" : " — no key"}</option>
    </select>
    <span class="hint">
      {#if status?.active}Using {label[status.active]}.{:else}Nothing usable yet: install Claude Code or Codex, or add a key.{/if}
    </span>
  </label>

  <label class="field">
    <span class="label">Model <em>optional · empty = the provider's default (required for OpenAI)</em></span>
    <input
      value={app.settings?.aiModel ?? ""}
      placeholder="e.g. sonnet, opus, gpt-5"
      onchange={(e) => save(() => (app.settings!.aiModel = (e.currentTarget as HTMLInputElement).value.trim()))}
    />
  </label>

  <div class="field">
    <span class="label">API keys <em>kept in the system keychain</em></span>
    {#each ["anthropic", "openai"] as p (p)}
      {@const has = p === "anthropic" ? status?.anthropicKey : status?.openaiKey}
      <div class="row">
        <span class="name">{p === "anthropic" ? "Anthropic" : "OpenAI"}</span>
        <span class="muted">{has ? "saved" : "none"}</span>
        <span class="spacer"></span>
        {#if has}<button class="mini" onclick={() => removeKey(p)}>Remove</button>{/if}
        <button class="mini" onclick={() => ((keyFor = p as "anthropic" | "openai"), (keyText = ""))}>{has ? "Replace" : "Add"}</button>
      </div>
    {/each}
    {#if keyFor}
      <div class="row">
        <input type="password" bind:value={keyText} placeholder="{keyFor === 'anthropic' ? 'sk-ant-…' : 'sk-…'}" autocomplete="off" />
        <button class="primary mini" onclick={saveKey} disabled={!keyText.trim()}>Save</button>
        <button class="mini" onclick={() => (keyFor = null)}>Cancel</button>
      </div>
    {/if}
  </div>

  <div class="field">
    <span class="label">AI per profile <em>off: nothing from that profile's repos is sent</em></span>
    {#each app.profiles as p (p.id)}
      <label class="check"><input type="checkbox" checked={!off(p.id)} onchange={() => toggleProfile(p.id)} /> {p.label}</label>
    {/each}
  </div>

  <label class="field">
    <span class="label">Also never send <em>one pattern per line, e.g. config/*.yml or *.sql</em></span>
    <textarea
      rows="3"
      bind:value={excludes}
      onchange={() => save(() => (app.settings!.aiExcludes = excludes.split("\n").map((x) => x.trim()).filter(Boolean)))}
    ></textarea>
  </label>

  <div class="row">
    <button onclick={test} disabled={testing || !status?.active}>{testing ? "Testing…" : "Test"}</button>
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
  code {
    font-family: var(--mono);
  }
</style>
