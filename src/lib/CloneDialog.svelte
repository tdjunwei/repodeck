<script lang="ts">
  import { toSlash } from "./platform";
  import { open } from "@tauri-apps/plugin-dialog";
  import { untrack } from "svelte";
  import { api, errorText, type RemoteRepo } from "./api";
  import { app } from "./store.svelte";
  import Icon from "./Icon.svelte";
  import { cloneBlocked, profileForDest } from "./cloneRules";

  let { onclose }: { onclose: () => void } = $props();

  // the profile this clone is for; starts as the current profile
  let profileId = $state(app.currentProfile?.id ?? "");
  const cloneProfile = $derived(app.profiles.find((p) => p.id === profileId));
  // Jira accounts have no repositories to clone
  const gitOf = (id: string | undefined) => app.connectionsOf(id).filter((c) => c.provider !== "jira");
  const own = $derived(gitOf(profileId));

  // a source is "url" or one of the profile's connection ids
  const sources = $derived(own.map((c) => ({ id: c.id, label: c.username, sub: c.host })));
  let tab = $state<string>(gitOf(app.currentProfile?.id)[0]?.id ?? "url");
  let parent = $state("");
  let url = $state("");
  let name = $state("");
  let nameEdited = $state(false);
  let busy = $state(false);
  let error = $state<string | null>(null);

  // switching profile (and only that): its accounts, its folder
  $effect(() => {
    const id = profileId;
    untrack(() => {
      const p = app.profiles.find((x) => x.id === id);
      if (!p) return;
      parent = !p.isDefault && p.folders[0] ? app.expand(p.folders[0]) : (app.settings?.roots[0] ?? "");
      tab = gitOf(p.id)[0]?.id ?? "url";
      picked = null;
      accountChoice = undefined;
    });
  });

  let cache = $state<Record<string, { loading: boolean; login?: string; repos: RemoteRepo[]; error?: string }>>({});
  const gh = $derived(cache[tab] ?? { loading: false, repos: [] });
  let search = $state("");
  let picked = $state<RemoteRepo | null>(null);

  const dest = $derived(parent && name ? `${parent.replace(/\/+$/, "")}/${name}` : "");
  const expanded = $derived(app.profiles.map((p) => ({ ...p, folders: p.folders.map((f) => app.expand(f)) })));
  const destProfile = $derived(dest ? profileForDest(expanded, dest) : undefined);
  // host of the URL being cloned
  const urlHost = $derived.by(() => {
    const u = url.trim();
    const m = /^(?:https?:\/\/(?:[^@/]+@)?|[^@]+@)([^/:]+)/i.exec(u);
    return m ? m[1].toLowerCase() : "";
  });

  // which of the profile's accounts the clone authenticates with
  const hostAccounts = $derived(urlHost ? own.filter((c) => c.host === urlHost) : []);
  let accountChoice = $state<string | null | undefined>(undefined); // undefined = automatic
  const account = $derived.by<string | null>(() => {
    if (tab !== "url") return tab; // cloning from an account's list
    if (accountChoice !== undefined) return accountChoice;
    return hostAccounts.length === 1 ? hostAccounts[0].id : null;
  });
  const accountConn = $derived(app.connections.find((c) => c.id === account));
  // an account clones only into its own profile's folders
  const blocked = $derived(
    accountConn && dest ? cloneBlocked(expanded, accountConn.profile, accountConn.username, dest) : null,
  );
  const filtered = $derived.by(() => {
    const q = search.trim().toLowerCase();
    const list = q ? gh.repos.filter((r) => r.fullName.toLowerCase().includes(q)) : gh.repos;
    const m = new Map<string, RemoteRepo[]>();
    for (const r of list.slice(0, 400)) {
      if (!m.has(r.owner)) m.set(r.owner, []);
      m.get(r.owner)!.push(r);
    }
    return [...m.entries()];
  });

  $effect(() => {
    const t = tab;
    if (t !== "url" && !cache[t]) load(t);
  });

  async function load(source: string) {
    cache[source] = { loading: true, repos: [] };
    try {
      const c = app.connections.find((x) => x.id === source);
      cache[source] = { loading: false, login: c?.username, repos: await api.connectionRepos(source) };
    } catch (e) {
      cache[source] = { loading: false, repos: [], error: errorText(e) };
    }
  }

  async function onUrl() {
    if (nameEdited) return;
    name = (await api.suggestRepoName(url)) ?? "";
  }

  function pick(r: RemoteRepo) {
    picked = r;
    url = r.cloneUrl;
    if (!nameEdited) name = r.name;
  }

  async function browse() {
    const p = await open({ directory: true, multiple: false, defaultPath: parent || undefined });
    if (typeof p === "string") parent = toSlash(p);
  }

  async function clone() {
    busy = true;
    error = null;
    try {
      const path = await api.cloneRepo(url, parent, name, account);
      app.toast("success", `Cloned ${name}`);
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
      <h2>Clone a repository</h2>
      <button class="close" onclick={onclose} disabled={busy}>✕</button>
    </div>
    <div class="body">
      <nav class="side">
        <label class="prof">
          <span>Profile</span>
          <select bind:value={profileId}>
            {#each app.profiles as p (p.id)}<option value={p.id}>{p.label}</option>{/each}
          </select>
        </label>
        {#each sources as src (src.id)}
          <button class:on={tab === src.id} onclick={() => (tab = src.id)}>
            <span>{src.label}</span><span class="sub">{src.sub}</span>
          </button>
        {/each}
        <button class:on={tab === "url"} onclick={() => (tab = "url")}>Clone with URL</button>
        <button class="connect" onclick={() => (onclose(), app.openSettings("profiles", profileId))}
          >＋ Connect account to {cloneProfile?.label ?? "profile"}…</button
        >
      </nav>

      <div class="main">
        <label class="field">
          <span>Where to clone to</span>
          <div class="row">
            <input bind:value={parent} placeholder="/path/to/folder" />
            <button onclick={browse}>Browse…</button>
          </div>
        </label>

        {#if tab === "url"}
          <label class="field">
            <span>URL</span>
            <input bind:value={url} oninput={onUrl} placeholder="https://github.com/owner/repo.git" />
          </label>
        {:else}
          <div class="field">
            <span>
              Repository
              {#if gh.login}<em>{gh.login} · {gh.repos.length} repos</em>{/if}
            </span>
            <input bind:value={search} placeholder="Search repositories…" />
            <div class="list">
              {#if gh.loading}
                <div class="muted pad">Loading repositories…</div>
              {:else if gh.error}
                <div class="error pad">{gh.error}</div>
              {:else}
                {#each filtered as [owner, repos] (owner)}
                  <div class="owner">{owner}</div>
                  {#each repos as r (r.fullName)}
                    <button class="remote" class:sel={picked?.fullName === r.fullName} onclick={() => pick(r)}>
                      <span class="lock">{r.private ? "🔒" : ""}</span>
                      <span class="rname">{r.name}</span>
                      {#if r.description}<span class="desc">{r.description}</span>{/if}
                    </button>
                  {/each}
                {/each}
              {/if}
            </div>
          </div>
        {/if}

        <label class="field">
          <span>Folder name</span>
          <input bind:value={name} oninput={() => (nameEdited = true)} placeholder="repo-name" />
        </label>

        {#if dest}
          <div class="preview">
            <div><Icon name="folder" /> <code>{dest}</code></div>
            {#if destProfile}
              <div class="muted">
                Commits here will use <strong>{destProfile.label}</strong>
                ({destProfile.userName ?? "?"} &lt;{destProfile.userEmail ?? "?"}&gt;)
              </div>
            {/if}
          </div>
        {/if}

        {#if urlHost && (hostAccounts.length || tab === "url")}
          <label class="field">
            <span>Clone as</span>
            {#if tab !== "url"}
              <div class="as">{accountConn?.username} <span class="muted">· {urlHost}</span></div>
            {:else}
              <select
                value={account ?? ""}
                onchange={(e) => (accountChoice = (e.currentTarget as HTMLSelectElement).value || null)}
              >
                {#each hostAccounts as c (c.id)}
                  <option value={c.id}>{c.username} ({c.method === "cli" ? "local CLI" : c.method})</option>
                {/each}
                <option value="">My normal git credentials</option>
              </select>
            {/if}
          </label>
          {#if blocked}
            <div class="error">{blocked}</div>
          {/if}
        {/if}

        {#if error}<div class="error">{error}</div>{/if}

        <div class="actions">
          <button onclick={onclose} disabled={busy}>Cancel</button>
          <button class="primary" onclick={clone} disabled={busy || !!blocked || !url.trim() || !parent.trim() || !name.trim()}>
            {busy ? "Cloning…" : "Clone"}
          </button>
        </div>
      </div>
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
    width: 820px;
    max-width: calc(100vw - 40px);
    max-height: calc(100vh - 60px);
    display: flex;
    flex-direction: column;
    background: var(--panel);
    border: 1px solid var(--line);
    border-radius: 12px;
    overflow: hidden;
  }
  .top {
    display: flex;
    align-items: center;
    padding: 14px 18px;
    border-bottom: 1px solid var(--line);
  }
  h2 {
    margin: 0;
    font-size: 16px;
  }
  .close {
    margin-left: auto;
    border: none;
    background: transparent;
  }
  .body {
    display: flex;
    min-height: 0;
    flex: 1;
  }
  .prof {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 11px;
    color: var(--muted);
    margin-bottom: 8px;
  }
  .side {
    width: 170px;
    padding: 10px;
    border-right: 1px solid var(--line);
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .side button {
    border: none;
    background: transparent;
    text-align: left;
    padding: 8px 10px;
  }
  .side button.on {
    background: var(--selected);
  }
  .side button {
    display: flex;
    flex-direction: column;
  }
  .side .sub {
    font-size: 11px;
    color: var(--muted);
  }
  .side .connect {
    color: var(--accent);
    margin-top: 8px;
    white-space: normal;
    line-height: 1.35;
  }
  /* long account names and hosts stay inside the side column */
  .side button {
    min-width: 0;
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .side button > span {
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .main {
    flex: 1;
    padding: 16px 18px;
    display: flex;
    flex-direction: column;
    gap: 14px;
    overflow-y: auto;
    min-width: 0;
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
    margin-left: 6px;
    opacity: 0.8;
  }
  .row {
    display: flex;
    gap: 8px;
  }
  .row input {
    flex: 1;
  }
  .list {
    height: 260px;
    overflow-y: auto;
    border: 1px solid var(--line);
    border-radius: 8px;
    background: var(--bg);
  }
  .owner {
    position: sticky;
    top: 0;
    background: var(--panel);
    font-size: 11px;
    font-weight: 600;
    letter-spacing: 0.05em;
    text-transform: uppercase;
    color: var(--muted);
    padding: 6px 10px;
  }
  .remote {
    all: unset;
    display: flex;
    gap: 8px;
    align-items: baseline;
    width: calc(100% - 20px);
    padding: 6px 10px;
    cursor: default;
  }
  .remote:hover {
    background: var(--hover);
  }
  .remote.sel {
    background: var(--selected);
  }
  .lock {
    width: 16px;
    font-size: 11px;
  }
  .rname {
    font-weight: 500;
  }
  .desc {
    color: var(--muted);
    font-size: 12px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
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
  .as {
    padding: 6px 0;
  }
  select {
    font: inherit;
    color: inherit;
    background: var(--bg);
    border: 1px solid var(--line);
    border-radius: 6px;
    padding: 6px 8px;
  }

  .pad {
    padding: 12px;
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
