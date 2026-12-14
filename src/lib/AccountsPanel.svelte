<script lang="ts">
  import { ask } from "@tauri-apps/plugin-dialog";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import { api, errorText, type Connection, type DeviceStart, type Profile, type ProviderId } from "./api";
  import { app } from "./store.svelte";
  import SshKeyPanel from "./SshKeyPanel.svelte";

  // the profile these accounts belong to
  let { profile, onchange }: { profile: Profile; onchange?: () => void } = $props();

  interface ProviderInfo {
    id: ProviderId;
    name: string;
    defaultHost: string;
    browser: boolean;
    cli?: string;
    tokenName: string;
    tokenHelp: string;
    tokenUrl: (host: string, org: string) => string;
  }

  const PROVIDERS: ProviderInfo[] = [
    {
      id: "github",
      name: "GitHub",
      defaultHost: "github.com",
      browser: true,
      cli: "gh",
      tokenName: "Personal access token",
      tokenHelp: "Fine-grained or classic token with repository read/write access.",
      tokenUrl: () => "https://github.com/settings/tokens?type=beta",
    },
    {
      id: "gitlab",
      name: "GitLab",
      defaultHost: "gitlab.com",
      browser: true,
      cli: "glab",
      tokenName: "Personal access token",
      tokenHelp: "Scope: api (merge requests need it), or read_api and write_repository to only clone and push.",
      tokenUrl: (h) => `https://${h}/-/user_settings/personal_access_tokens`,
    },
    {
      id: "bitbucket",
      name: "Bitbucket",
      defaultHost: "bitbucket.org",
      browser: false,
      tokenName: "API token",
      tokenHelp:
        "Create an API token with scopes read:user:bitbucket, read:repository:bitbucket, write:repository:bitbucket, read:pullrequest:bitbucket, write:pullrequest:bitbucket. Bitbucket Cloud has no secret-free browser sign-in.",
      tokenUrl: () => "https://id.atlassian.com/manage-profile/security/api-tokens",
    },
    {
      id: "azure",
      name: "Azure DevOps",
      defaultHost: "dev.azure.com",
      browser: false,
      tokenName: "Personal access token",
      tokenHelp: "Scope: Code (Read & write). Browser sign-in comes later.",
      tokenUrl: (_h, org) => `https://dev.azure.com/${org || "<organization>"}/_usersSettings/tokens`,
    },
    {
      id: "jira",
      name: "Jira",
      defaultHost: "",
      browser: false,
      tokenName: "API token",
      tokenHelp: "Jira Cloud: an Atlassian API token with your account email. RepoDeck only reads issues.",
      tokenUrl: () => "https://id.atlassian.com/manage-profile/security/api-tokens",
    },
  ];

  const jiraCloud = (h: string) => !h.trim() || /\.(atlassian\.net|jira\.com)\/?$/i.test(h.trim().replace(/^https?:\/\//, ""));
  const isCloud = (h: string) => !h.trim() || h.trim().toLowerCase() === "bitbucket.org";

  // unannounced hosts and services show only with Settings → About → experimental
  const experimental = $derived(app.settings?.experimental ?? false);

  // which provider card has its connect form open, and in which mode
  let open = $state<{ id: ProviderId; mode: "browser" | "token" | "cli" } | null>(null);
  let host = $state("");
  let clientId = $state("");
  let token = $state("");
  let login = $state("");
  let orgs = $state("");
  let busy = $state(false);
  let error = $state<string | null>(null);
  // accounts the local CLI is signed in to, per provider (undefined: not checked yet)
  let cliLogins = $state<Record<string, string[] | undefined>>({});
  let device = $state<(DeviceStart & { provider: ProviderId; host: string; custom: boolean }) | null>(null);
  let cancelled = false;

  function start(p: ProviderInfo, mode: "browser" | "token" | "cli") {
    open = { id: p.id, mode };
    host = p.defaultHost;
    clientId = "";
    token = "";
    login = "";
    orgs = "";
    error = null;
    if (mode === "cli") {
      cliLogins[p.id] = undefined;
      api.cliAccounts(p.id).then((l) => (cliLogins[p.id] = l));
    }
  }

  const byProvider = (id: ProviderId) =>
    app.connections.filter((c) => c.provider === id && c.profile === profile.id);

  async function done(c: Connection) {
    await app.loadConnections();
    onchange?.();
    open = null;
    device = null;
    app.toast("success", `Connected ${c.username} on ${c.host} to ${profile.label}`);
  }

  async function connectToken(p: ProviderInfo) {
    busy = true;
    error = null;
    try {
      const list = orgs.split(/[,\s]+/).filter(Boolean);
      await done(await api.connectToken(p.id, host.trim() || p.defaultHost, token, login || null, list, profile.id));
    } catch (e) {
      error = errorText(e);
    } finally {
      busy = false;
    }
  }

  async function connectCli(p: ProviderInfo, username: string) {
    busy = true;
    error = null;
    try {
      await done(await api.connectCli(p.id, profile.id, username));
    } catch (e) {
      error = errorText(e);
    } finally {
      busy = false;
    }
  }

  async function startBrowser(p: ProviderInfo) {
    busy = true;
    error = null;
    cancelled = false;
    try {
      const h = host.trim().toLowerCase();
      const custom = clientId.trim();
      const d = await api.deviceStart(p.id, h, custom || null);
      device = { ...d, provider: p.id, host: h, custom: !!custom };
      await navigator.clipboard.writeText(d.userCode).catch(() => {});
      await openUrl(d.verificationUri);
      poll();
    } catch (e) {
      error = errorText(e);
    } finally {
      busy = false;
    }
  }

  async function poll() {
    let wait = (device?.interval ?? 5) * 1000;
    const deadline = Date.now() + (device?.expiresIn ?? 900) * 1000;
    while (device && !cancelled && Date.now() < deadline) {
      await new Promise((r) => setTimeout(r, wait));
      if (!device || cancelled) return;
      try {
        const r = await api.devicePoll(
          device.provider,
          device.host,
          device.clientId,
          device.deviceCode,
          device.custom,
          profile.id,
        );
        if (r.status === "Done") return done(r.connection);
        if (r.status === "SlowDown") wait += 5000;
        if (r.status === "Denied") {
          error = r.message;
          device = null;
          return;
        }
      } catch (e) {
        error = errorText(e);
        device = null;
        return;
      }
    }
    if (device && !cancelled) {
      error = "The code expired. Start again.";
      device = null;
    }
  }

  function cancelDevice() {
    cancelled = true;
    device = null;
  }

  async function remove(c: Connection) {
    const ok = await ask(
      `Disconnect ${c.username} on ${c.host} from ${profile.label}? ${c.method === "cli" ? "" : "Its saved token is removed unless another profile still uses it. "}You can connect again any time.`,
      { title: "RepoDeck", kind: "warning" },
    );
    if (!ok) return;
    try {
      await api.disconnect(c.id);
      await app.loadConnections();
      onchange?.();
    } catch (e) {
      app.toast("error", errorText(e));
    }
  }

  const methodLabel = { oauth: "browser sign-in", token: "token", cli: "local CLI" } as const;
</script>

<div class="accounts">
  <p class="intro">
    Accounts of <strong>{profile.label}</strong>. RepoDeck uses them for this profile's repos (fetch, pull, push) and
    lists their repositories when you clone with this profile. {#if !profile.isDefault}Connecting also sets this
    profile's push account, so Terminal git in its folders uses the same account.{/if} Tokens stay in the system
    keychain. To sign in to a different account with the browser, switch accounts on the website first or use a private
    window.
  </p>

  {#each PROVIDERS.filter((x) => experimental || x.id === "github" || x.id === "gitlab") as p (p.id)}
    {@const list = byProvider(p.id)}
    <section class="card">
      <div class="head">
        <strong>{p.name}</strong>
        <span class="spacer"></span>
        {#if list.length}<span class="muted small">add another:</span>{/if}
        {#if p.browser}<button onclick={() => start(p, "browser")}>Sign in with browser</button>{/if}
        {#if p.cli}<button onclick={() => start(p, "cli")}>Use {p.cli}</button>{/if}
        <button onclick={() => start(p, "token")} title={p.tokenName}>Use token</button>
      </div>

      {#each list as c (c.id)}
        <div class="conn">
          <span class="avatar">{c.username.slice(0, 1).toUpperCase()}</span>
          <div class="who">
            <div>
              <strong>{c.username}</strong>
              <span class="muted">· {c.host}{c.orgs.length ? ` · ${c.orgs.join(", ")}` : ""}</span>
            </div>
            <div class="muted small">
              {methodLabel[c.method]}
              {#if c.needsReconnect}<span class="bad"> · sign-in expired, connect again</span>{/if}
            </div>
          </div>
          <button class="danger" onclick={() => remove(c)}>Disconnect</button>
        </div>
        {#if c.provider === "github" || c.provider === "gitlab"}
          <SshKeyPanel conn={c} isDefault={profile.isDefault} />
        {/if}
      {:else}
        <div class="muted small">Not connected.</div>
      {/each}

      {#if open?.id === p.id}
        <div class="form">
          {#if open.mode === "browser"}
            {#if experimental && (p.id === "gitlab" || p.id === "github")}
              <label
                >Server <em>{p.id === "github" ? "github.com or a GitHub Enterprise Server" : "gitlab.com or a self-managed GitLab"}</em>
                <input bind:value={host} placeholder={p.defaultHost} /></label
              >
              {#if host.trim().toLowerCase() !== p.defaultHost}
                <label
                  >Client ID of an OAuth app on this server <em
                    >{p.id === "github" ? "device flow enabled" : "non-confidential, device grant allowed"}</em
                  >
                  <input bind:value={clientId} placeholder="client id" /></label
                >
              {/if}
            {/if}
            {#if device}
              <div class="device">
                <div>Enter this code on the page that just opened (it's on your clipboard):</div>
                <div class="code">{device.userCode}</div>
                <div class="row">
                  <button onclick={() => openUrl(device!.verificationUri)}>Open the page again</button>
                  <button onclick={cancelDevice}>Cancel</button>
                  <span class="muted small">Waiting for you to approve…</span>
                </div>
              </div>
            {:else}
              <div class="row">
                <button class="primary" onclick={() => startBrowser(p)} disabled={busy}>
                  {busy ? "Starting…" : "Continue in browser"}
                </button>
                <button onclick={() => (open = null)}>Cancel</button>
              </div>
            {/if}
          {:else if open.mode === "cli"}
            {#if cliLogins[p.id] === undefined}
              <div class="muted small">Checking {p.cli}…</div>
            {:else if cliLogins[p.id]!.length}
              <div>
                Which {p.cli} account belongs to {profile.label}? RepoDeck asks {p.cli} for that account's credentials and
                never sees a token. To add another account, run <code>{p.cli} auth login</code> in Terminal.
              </div>
              <div class="row wrap">
                {#each cliLogins[p.id]! as name (name)}
                  <button class="primary" onclick={() => connectCli(p, name)} disabled={busy}>Use {name}</button>
                {/each}
                <button onclick={() => (open = null)}>Cancel</button>
              </div>
            {:else}
              <div class="muted small">
                {p.cli} is not installed or not signed in. Install it and run <code>{p.cli} auth login</code> in Terminal,
                then try again.
              </div>
            {/if}
          {:else}
            {#if experimental && (p.id === "gitlab" || p.id === "github")}
              <label>Server <input bind:value={host} placeholder={p.defaultHost} /></label>
            {/if}
            {#if p.id === "bitbucket"}
              <label>Server <em>bitbucket.org, or a Data Center such as git.corp or https://git.corp:7990/bitbucket</em> <input bind:value={host} placeholder={p.defaultHost} /></label>
              {#if isCloud(host)}
                <label>Atlassian account email <input bind:value={login} placeholder="you@example.com" /></label>
              {/if}
            {/if}
            {#if p.id === "jira"}
              <label>Site <em>yourcompany.atlassian.net, or your Jira Data Center URL</em> <input bind:value={host} placeholder="yourcompany.atlassian.net" /></label>
              {#if jiraCloud(host)}
                <label>Atlassian account email <input bind:value={login} placeholder="you@example.com" /></label>
              {/if}
            {/if}
            {#if p.id === "azure"}
              <label>Organizations <em>comma separated</em> <input bind:value={orgs} placeholder="contoso, fabrikam" /></label>
            {/if}
            <label>{p.tokenName} <input type="password" bind:value={token} autocomplete="off" /></label>
            <div class="muted small">
              {p.id === "bitbucket" && !isCloud(host)
                ? "An HTTP access token from your profile (Manage account → HTTP access tokens) with Repository write permission."
                : p.id === "jira" && host.trim() && !jiraCloud(host)
                  ? "A personal access token from your Jira profile (Personal Access Tokens). RepoDeck only reads issues."
                  : p.tokenHelp}
              <button class="link" onclick={() => openUrl(p.id === "jira" && host.trim() && !jiraCloud(host) ? `${host.includes("://") ? host.trim().replace(/\/+$/, "") : `https://${host.trim()}`}/secure/ViewProfile.jspa?selectedTab=com.atlassian.pats.pats-plugin:jira-user-personal-access-tokens` : p.id === "bitbucket" && !isCloud(host) ? `${host.includes("://") ? host.trim().replace(/\/+$/, "") : `https://${host.trim()}`}/plugins/servlet/access-tokens/manage` : p.tokenUrl(host.trim(), orgs.split(/[,\s]+/)[0] ?? ""))}
                >Create one…</button
              >
            </div>
            <div class="row">
              <button class="primary" onclick={() => connectToken(p)} disabled={busy || !token.trim()}>
                {busy ? "Checking…" : "Connect"}
              </button>
              <button onclick={() => (open = null)}>Cancel</button>
            </div>
          {/if}
          {#if error}<div class="error">{error}</div>{/if}
        </div>
      {/if}
    </section>
  {/each}
</div>

<style>
  .accounts {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .wrap {
    flex-wrap: wrap;
  }
  .intro {
    margin: 0;
    font-size: 12px;
    color: var(--muted);
    line-height: 1.5;
  }
  .card {
    border: 1px solid var(--line);
    border-radius: 10px;
    padding: 12px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .head {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .head button {
    font-size: 12px;
    padding: 3px 9px;
  }
  .spacer {
    flex: 1;
  }
  .conn {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 6px 0;
  }
  .avatar {
    width: 28px;
    height: 28px;
    border-radius: 50%;
    display: grid;
    place-items: center;
    font-weight: 700;
    background: var(--accent);
    color: white;
    flex: 0 0 28px;
  }
  .who {
    flex: 1;
    min-width: 0;
  }
  .form {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 10px;
    border-radius: 8px;
    background: var(--bg);
  }
  label {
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
  .row {
    display: flex;
    gap: 8px;
    align-items: center;
  }
  .device {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .code {
    font-family: var(--mono);
    font-size: 24px;
    letter-spacing: 0.15em;
    font-weight: 700;
  }
  .muted {
    color: var(--muted);
  }
  .small {
    font-size: 12px;
  }
  .bad,
  .error {
    color: var(--bad);
  }
  .error {
    font-size: 12px;
    white-space: pre-wrap;
  }
  .danger {
    color: var(--bad);
  }
  .link {
    all: unset;
    color: var(--accent);
    cursor: pointer;
  }
  code {
    font-family: var(--mono);
  }
</style>
