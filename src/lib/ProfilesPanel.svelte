<script lang="ts">
  import { t } from "./i18n/index.svelte";
  import Rich from "./Rich.svelte";
  import { ask } from "./dialog.svelte";
  import { profileName } from "./names";
  import { isWindows, toSlash } from "./platform";
  import { open } from "@tauri-apps/plugin-dialog";
  import { untrack } from "svelte";
  import { api, errorText, type Profile } from "./api";
  import { draftOf, keepTyping, type Draft } from "./profileDraft";

  const COMMON_HOSTS = ["github.com", "gitlab.com", "bitbucket.org", "dev.azure.com"];
  import { app } from "./store.svelte";
  import AccountsPanel from "./AccountsPanel.svelte";
  import { signIn } from "./signInNow";

  let { initialId, origin }: { initialId?: string; origin?: string } = $props();

  let selectedId = $state<string | null>(untrack(() => initialId ?? app.profiles[0]?.id ?? null));
  let draft = $state<Draft | null>(null);
  let base: Draft | null = null; // the form as it was opened or last sent: what differs was typed since
  let saving = $state(false);
  let panel: HTMLElement;
  // another tab, or the settings were closed: what happens now is said in a message. A tab that is
  // gliding away is still there for a moment, but inert.
  const closed = () => !panel?.isConnected || !!panel.closest("[inert]");
  let error = $state<string | null>(null);

  const selected = $derived(app.profiles.find((p) => p.id === selectedId) ?? null);
  const isNew = $derived(draft?.id === null);
  const isDefault = $derived(!!selected?.isDefault && !isNew);

  function slug(label: string) {
    return label
      .trim()
      .toLowerCase()
      .replace(/[^a-z0-9]+/g, "-")
      .replace(/^-+|-+$/g, "");
  }

  function load(p: Profile) {
    draft = draftOf(p);
    base = draftOf(p);
    error = null;
  }

  function select(p: Profile) {
    selectedId = p.id;
    load(p);
  }

  // open on the requested profile, or the one that is signing in with the browser; when the repo's
  // identity is not a profile, open on nothing
  untrack(() => {
    const byId = (id: string | null | undefined) => app.profiles.find((p) => p.id === id);
    const first = initialId ? byId(initialId) : origin ? undefined : (byId(signIn.profileId) ?? app.profiles[0]);
    if (first) select(first);
    else selectedId = null;
  });

  function startNew() {
    selectedId = null;
    draft = { id: null, label: "", userName: "", userEmail: "", accounts: [], folders: [] };
    error = null;
  }

  async function addFolder() {
    if (!draft) return;
    const picked = await open({ directory: true, multiple: false, defaultPath: app.settings?.roots[0] });
    if (typeof picked === "string" && !draft.folders.includes(toSlash(picked))) draft.folders = [...draft.folders, toSlash(picked)];
  }

  async function save() {
    if (!draft) return;
    const sent = $state.snapshot(draft);
    const form = draft;
    base = sent;
    saving = true;
    error = null;
    // another profile can be opened meanwhile: this one's result must not replace that form
    const stillOpen = () => !closed() && !!draft && (draft === form || (sent.id !== null && draft.id === sent.id));
    try {
      const saved = await api.saveProfile(sent);
      await app.refreshAll(); // the profiles too
      app.version++;
      if (stillOpen()) {
        draft = keepTyping($state.snapshot(draft!), base!, saved);
        base = draftOf(saved);
        selectedId = saved.id;
      }
      app.toast("success", saved.userEmail ? t("profiles.saved", { name: saved.label, email: saved.userEmail }) : t("profiles.savedNoEmail", { name: saved.label }));
    } catch (e) {
      if (stillOpen()) error = errorText(e);
      else app.toast("error", errorText(e));
    } finally {
      saving = false;
    }
  }

  async function remove() {
    if (!selected || selected.isDefault) return;
    const ok = await ask(
      t("profiles.askRemove", { name: selected.label, file: selected.displayPath }),
      { kind: "warning" },
    );
    if (!ok) return;
    const gone = selected.id;
    try {
      await api.deleteProfile(gone);
      await app.refreshAll(); // the profiles too
      app.version++;
      const first = app.profiles[0];
      if (first && selectedId === gone) select(first);
    } catch (e) {
      if (!closed() && selectedId === gone) error = errorText(e);
      else app.toast("error", errorText(e));
    }
  }

  // connecting writes the push account into the profile file: pick that up
  async function accountsChanged() {
    const id = selectedId;
    await app.loadProfiles();
    if (selectedId !== id) return;
    const p = app.profiles.find((x) => x.id === selectedId);
    if (p && draft) draft.accounts = p.accounts.map((a) => ({ ...a }));
  }

  const connected = (host: string, username: string) =>
    app.connections.some((c) => c.profile === draft?.id && c.host === host.trim() && c.username === username.trim());

  function repoCount(p: Profile) {
    return app.repoPaths.filter((r) => app.profileOf(r)?.id === p.id).length;
  }
</script>

<div class="panel" bind:this={panel}>
  <div class="list">
    {#each app.profiles as p (p.id)}
      <button class="item" class:sel={!isNew && selectedId === p.id} onclick={() => select(p)}>
        <span class="avatar">{(p.userName ?? profileName(p)).slice(0, 1).toUpperCase()}</span>
        <span class="meta">
          <span class="name">{profileName(p)}{#if !p.writable}<span class="ro">{t("profiles.readOnly")}</span>{/if}</span>
          <span class="sub">{p.userEmail ?? t("common.noEmail")}</span>
        </span>
        <span class="count" title={t("profiles.count")}>{repoCount(p)}</span>
      </button>
    {/each}
    <button class="new" class:sel={isNew} onclick={startNew}>+ {t("profiles.new")}</button>
  </div>

  <div class="editor">
    {#if !draft && origin}
      <div class="warn">
        <Rich k="profiles.elsewhere" args={{ file: origin }} />
      </div>
    {/if}
    {#if draft}
      <div class="head">
        {#if isNew}
          <h3>{t("profiles.new")}</h3>
          <div class="muted"><Rich k="profiles.savedAs" args={{ file: `~/.gitconfig-${slug(draft.label) || "…"}` }} /></div>
        {:else if isDefault}
          <h3>{t("profile.default")}</h3>
          <div class="muted"><Rich k="profiles.defaultUse" args={{ file: selected?.displayPath ?? "" }} /></div>
          <div class="muted"><Rich k="profiles.defaultReadOnly" /></div>
        {:else}
          <h3>{selected?.label}</h3>
          <div class="muted"><code>{selected?.displayPath}</code></div>
        {/if}
      </div>

      {#if selected && !selected.writable && !isNew}
        <div class="warn">
          <Rich k={isWindows ? "profiles.cantWriteWindows" : "profiles.cantWrite"} args={{ file: selected.displayPath }} />
          {#if !isWindows}<pre>sudo chown $(whoami) "{selected.id}"</pre>{/if}
        </div>
      {/if}

      {#if isNew}
        <label class="field">
          <span>{t("profiles.name")}</span>
          <input bind:value={draft.label} placeholder={t("profiles.namePlaceholder")} />
        </label>
      {/if}
      <label class="field">
        <span>{t("profiles.commitName")} <em>user.name</em></span>
        <input bind:value={draft.userName} placeholder={t("profiles.yourName")} disabled={isDefault} />
      </label>
      <label class="field">
        <span>{t("profiles.commitEmail")} <em>user.email</em></span>
        <input bind:value={draft.userEmail} placeholder="you@example.com" disabled={isDefault} />
      </label>
      {#if selected && !isNew}
        <div class="field">
          <span>{t("profiles.accounts")}</span>
          {#key selected.id}<AccountsPanel profile={selected} onchange={accountsChanged} />{/key}
        </div>
      {/if}

      <details class="field" open={draft.accounts.some((a) => a.username.trim() && !connected(a.host, a.username))}>
        <summary>{t("profiles.pushAccounts")} <em>{t("profiles.pushAccountsHint")}</em></summary>
        {#each draft.accounts as a, i (i)}
          <div class="acct">
            <input list="hosts" bind:value={a.host} placeholder="github.com" disabled={isDefault} />
            <input bind:value={a.username} placeholder={t("profiles.username")} list={`users-${i}`} disabled={isDefault} />
            <datalist id={`users-${i}`}>
              {#each app.connections.filter((c) => c.profile === draft!.id && c.host === a.host.trim()) as c (c.id)}<option value={c.username}></option>{/each}
            </datalist>
            {#if !isDefault}
              <button onclick={() => (draft!.accounts = draft!.accounts.filter((_, k) => k !== i))} title={t("common.remove")}>×</button>
            {/if}
          </div>
          {#if a.host.trim() && a.username.trim() && !connected(a.host, a.username)}
            <div class="hint">
              {t("profiles.notConnected", { user: a.username, host: a.host })}
            </div>
          {/if}
        {/each}
        {#if !isDefault}
          <button
            class="add"
            onclick={() => {
              const used = draft!.accounts.map((x) => x.host);
              const host = COMMON_HOSTS.find((h) => !used.includes(h)) ?? "";
              draft!.accounts = [...draft!.accounts, { host, username: "" }];
            }}>+ {t("profiles.addAccount")}</button
          >
        {/if}
        <datalist id="hosts">
          {#each COMMON_HOSTS as h (h)}<option value={h}></option>{/each}
        </datalist>
      </details>

      {#if !isDefault}
        <div class="field">
          <span>{t("profiles.folders")}</span>
          {#each draft.folders as f, i (f)}
            <div class="folder">
              <code>{f}</code>
              <button onclick={() => (draft!.folders = draft!.folders.filter((_, k) => k !== i))} title={t("common.remove")}>×</button>
            </div>
          {/each}
          <button class="add" onclick={addFolder}>+ {t("common.addFolder")}</button>
        </div>
      {/if}

      {#if selected?.otherConditions.length && !isNew}
        <div class="field">
          <span>{t("profiles.otherConditions")}</span>
          {#each selected.otherConditions as c (c)}<code class="cond">{c}</code>{/each}
        </div>
      {/if}


      {#if error}<div class="error">{error}</div>{/if}

      <div class="actions">
        {#if !isNew && !isDefault}
          <button class="danger" onclick={remove}>{t("profiles.remove")}</button>
        {/if}
        <span class="spacer"></span>
        {#if !isDefault}
          <button class="primary" onclick={save} disabled={saving || (isNew && !slug(draft.label))}>
            {saving ? t("profiles.saving") : isNew ? t("profiles.create") : t("common.save")}
          </button>
        {/if}
      </div>
    {:else if !origin}
      <div class="muted">{t("profiles.select")}</div>
    {/if}
  </div>
</div>

<style>
  .panel {
    display: flex;
    gap: 16px;
    flex: 1;
    min-height: 0;
  }
  .list {
    width: 230px;
    flex: 0 0 230px;
    display: flex;
    flex-direction: column;
    gap: 2px;
    border-right: 1px solid var(--line);
    padding-right: 12px;
    overflow-y: auto;
  }
  .item,
  .new {
    all: unset;
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 8px;
    border-radius: 8px;
    cursor: default;
  }
  .item:hover,
  .new:hover {
    background: var(--hover);
  }
  .item.sel,
  .new.sel {
    background: var(--selected);
  }
  .new {
    color: var(--accent);
    margin-top: 6px;
  }
  .avatar {
    width: 28px;
    height: 28px;
    flex: 0 0 28px;
    border-radius: 50%;
    display: grid;
    place-items: center;
    font-weight: 700;
    color: white;
    background: var(--fill);
  }
  .meta {
    display: flex;
    flex-direction: column;
    min-width: 0;
    flex: 1;
  }
  .name {
    font-weight: 600;
  }
  .sub {
    font-size: 11.5px;
    color: var(--muted);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .ro {
    margin-left: 6px;
    font-size: 10px;
    color: var(--warn);
    font-weight: 400;
  }
  .count {
    font-size: 11px;
    background: var(--hover);
    border-radius: 8px;
    padding: 0 7px;
    color: var(--muted);
  }
  .editor {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 12px;
    overflow-y: auto;
    padding-right: 4px;
  }
  h3 {
    margin: 0 0 2px;
    font-size: 15px;
  }
  .muted {
    color: var(--muted);
    font-size: 12px;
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
  em {
    font-style: normal;
    opacity: 0.7;
    margin-left: 4px;
  }
  .folder {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 8px;
    padding: 5px 8px;
    border: 1px solid var(--line);
    border-radius: 6px;
  }
  .acct {
    display: flex;
    gap: 6px;
  }
  .hint {
    font-size: 11.5px;
    color: var(--warn);
  }
  .acct input:first-child {
    flex: 0 0 42%;
  }
  .acct input {
    flex: 1;
    min-width: 0;
  }
  .folder code,
  .cond {
    font-size: 12px;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .folder button {
    flex: none;
  }
  .add {
    align-self: flex-start;
  }
  summary {
    font-size: 12px;
    color: var(--muted);
    cursor: pointer;
  }
  details[open] {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .warn {
    font-size: 12px;
    padding: 10px;
    border-radius: 8px;
    background: var(--warn-bg);
  }
  .warn pre {
    margin: 6px 0 0;
    font-family: var(--mono);
    user-select: text;
  }
  .error {
    color: var(--bad);
    white-space: pre-wrap;
    font-size: 12px;
  }
  .actions {
    display: flex;
    gap: 8px;
  }
  .spacer {
    flex: 1;
  }
  .danger {
    color: var(--bad);
  }
  code {
    font-family: var(--mono);
  }
</style>
