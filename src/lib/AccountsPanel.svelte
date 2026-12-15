<script lang="ts">
  import { t, backendText } from "./i18n/index.svelte";
  import Rich from "./Rich.svelte";
  import { ask } from "./dialog";
  import { profileName } from "./names";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import { api, errorText, type Connection, type DeviceStart, type Profile, type ProviderId } from "./api";
  import { atMost, waitForApproval } from "./signIn";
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

  const PROVIDERS = $derived<ProviderInfo[]>([
    {
      id: "github",
      name: "GitHub",
      defaultHost: "github.com",
      browser: true,
      cli: "gh",
      tokenName: t("accounts.pat"),
      tokenHelp: t("accounts.githubHelp"),
      tokenUrl: () => "https://github.com/settings/tokens?type=beta",
    },
    {
      id: "gitlab",
      name: "GitLab",
      defaultHost: "gitlab.com",
      browser: true,
      cli: "glab",
      tokenName: t("accounts.pat"),
      tokenHelp: t("accounts.gitlabHelp"),
      tokenUrl: (h) => `https://${h}/-/user_settings/personal_access_tokens`,
    },
    {
      id: "bitbucket",
      name: "Bitbucket",
      defaultHost: "bitbucket.org",
      browser: false,
      tokenName: t("accounts.apiToken"),
      tokenHelp:
        t("accounts.bitbucketHelp"),
      tokenUrl: () => "https://id.atlassian.com/manage-profile/security/api-tokens",
    },
    {
      id: "azure",
      name: "Azure DevOps",
      defaultHost: "dev.azure.com",
      browser: false,
      tokenName: t("accounts.pat"),
      tokenHelp: t("accounts.azureHelp"),
      tokenUrl: (_h, org) => `https://dev.azure.com/${org || "<organization>"}/_usersSettings/tokens`,
    },
    {
      id: "jira",
      name: "Jira",
      defaultHost: "",
      browser: false,
      tokenName: t("accounts.apiToken"),
      tokenHelp: t("accounts.jiraHelp"),
      tokenUrl: () => "https://id.atlassian.com/manage-profile/security/api-tokens",
    },
  ]);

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
  /** Counts sign-ins: whatever belongs to an earlier or cancelled one stops. */
  let attempt = 0;
  let copied = $state<boolean | null>(null);

  function start(p: ProviderInfo, mode: "browser" | "token" | "cli") {
    cancelDevice();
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

  async function done(c: Connection, to = profile) {
    await app.loadConnections();
    onchange?.();
    open = null;
    device = null;
    app.toast("success", t("accounts.connected", { user: c.username, host: c.host, profile: profileName(to) }));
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
    const mine = ++attempt;
    // read once: another profile may be open by the time it is approved
    const to = profile;
    try {
      const h = host.trim().toLowerCase();
      const custom = clientId.trim();
      const d = await api.deviceStart(p.id, h, custom || null);
      if (mine !== attempt) return;
      device = { ...d, provider: p.id, host: h, custom: !!custom };
      finish(mine, device, to);
      // the page takes the focus, and copying needs it; but copying may also never end
      await atMost(1000, copyCode());
      if (mine === attempt) await openUrl(d.verificationUri);
    } catch (e) {
      if (mine === attempt) error = errorText(e);
    } finally {
      busy = false;
    }
  }

  async function copyCode() {
    const mine = attempt;
    copied = null;
    let ok = true;
    try {
      await navigator.clipboard.writeText(device!.userCode);
    } catch {
      ok = false;
    }
    if (mine === attempt) copied = ok;
  }

  async function finish(mine: number, d: NonNullable<typeof device>, to: Profile) {
    const current = () => mine === attempt;
    try {
      const r = await waitForApproval(d, () => api.devicePoll(d.provider, d.host, d.clientId, d.deviceCode, d.custom, to.id), current);
      if (!r) return;
      if (r.status === "done") {
        if (current()) return await done(r.connection, to);
        // cancelled while the approval came in: it is connected all the same
        await app.loadConnections();
        onchange?.();
        return;
      }
      error = r.status === "denied" ? backendText(r.message) : t("accounts.codeExpired");
    } catch (e) {
      if (!current()) return;
      error = errorText(e);
    }
    device = null;
  }

  function cancelDevice() {
    attempt++;
    device = null;
    copied = null;
  }

  async function remove(c: Connection) {
    const ok = await ask(
      t(c.method === "cli" ? "accounts.askDisconnectCli" : "accounts.askDisconnect", {
        user: c.username,
        host: c.host,
        profile: profileName(profile),
      }),
      { kind: "warning" },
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

  const methodLabel = (m: Connection["method"]) => (m === "oauth" ? t("accounts.byBrowser") : m === "cli" ? t("accounts.byCli") : t("accounts.byToken"));
</script>

<div class="accounts">
  <p class="intro">
    <Rich k={profile.isDefault ? "accounts.introDefault" : "accounts.intro"} args={{ profile: profileName(profile) }} />
  </p>

  {#each PROVIDERS.filter((x) => experimental || x.id === "github" || x.id === "gitlab") as p (p.id)}
    {@const list = byProvider(p.id)}
    <section class="card">
      <div class="head">
        <strong>{p.name}</strong>
        <span class="spacer"></span>
        {#if list.length}<span class="muted small">{t("accounts.addAnother")}</span>{/if}
        {#if p.browser}<button onclick={() => start(p, "browser")}>{t("accounts.signIn")}</button>{/if}
        {#if p.cli}<button onclick={() => start(p, "cli")}>{t("accounts.use", { name: p.cli })}</button>{/if}
        <button onclick={() => start(p, "token")} title={p.tokenName}>{t("accounts.useToken")}</button>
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
              {methodLabel(c.method)}
              {#if c.needsReconnect}<span class="bad">{" · "}{t("accounts.expired")}</span>{/if}
            </div>
          </div>
          <button class="danger" onclick={() => remove(c)}>{t("accounts.disconnect")}</button>
        </div>
        {#if c.provider === "github" || c.provider === "gitlab"}
          <SshKeyPanel conn={c} isDefault={profile.isDefault} />
        {/if}
      {:else}
        <div class="muted small">{t("accounts.none")}</div>
      {/each}

      {#if open?.id === p.id}
        <div class="form">
          {#if open.mode === "browser"}
            {#if experimental && (p.id === "gitlab" || p.id === "github")}
              <label
                >{t("accounts.server")} <em>{p.id === "github" ? t("accounts.serverGithub") : t("accounts.serverGitlab")}</em>
                <input bind:value={host} placeholder={p.defaultHost} /></label
              >
              {#if host.trim().toLowerCase() !== p.defaultHost}
                <label
                  >{t("accounts.clientId")} <em
                    >{p.id === "github" ? t("accounts.clientIdGithub") : t("accounts.clientIdGitlab")}</em
                  >
                  <input bind:value={clientId} placeholder={t("accounts.clientIdPlaceholder")} /></label
                >
              {/if}
            {/if}
            {#if device}
              <div class="device">
                <div>{t("accounts.enterCode")}</div>
                <div class="row">
                  <div class="code">{device.userCode}</div>
                  <button onclick={copyCode}>{copied ? t("accounts.codeCopied") : t("accounts.copyCode")}</button>
                </div>
                {#if copied === false}<div class="muted small">{t("accounts.copyFailed")}</div>{/if}
                <div class="row">
                  <button onclick={() => openUrl(device!.verificationUri)}>{t("accounts.openAgain")}</button>
                  <button onclick={cancelDevice}>{t("common.cancel")}</button>
                  <span class="muted small">{t("accounts.waiting")}</span>
                </div>
              </div>
            {:else}
              <div class="row">
                <button class="primary" onclick={() => startBrowser(p)} disabled={busy}>
                  {busy ? t("accounts.starting") : t("accounts.continue")}
                </button>
                <button onclick={() => (cancelDevice(), (open = null))}>{t("common.cancel")}</button>
              </div>
            {/if}
          {:else if open.mode === "cli"}
            {#if cliLogins[p.id] === undefined}
              <div class="muted small">{t("accounts.checkingCli", { cli: p.cli! })}</div>
            {:else if cliLogins[p.id]!.length}
              <div>
                <Rich k="accounts.whichCli" args={{ cli: p.cli!, profile: profileName(profile) }} />
              </div>
              <div class="row wrap">
                {#each cliLogins[p.id]! as name (name)}
                  <button class="primary" onclick={() => connectCli(p, name)} disabled={busy}>{t("accounts.use", { name })}</button>
                {/each}
                <button onclick={() => (open = null)}>{t("common.cancel")}</button>
              </div>
            {:else}
              <div class="muted small">
                <Rich k="accounts.noCli" args={{ cli: p.cli! }} />
              </div>
            {/if}
          {:else}
            {#if experimental && (p.id === "gitlab" || p.id === "github")}
              <label>{t("accounts.server")} <input bind:value={host} placeholder={p.defaultHost} /></label>
            {/if}
            {#if p.id === "bitbucket"}
              <label>{t("accounts.server")} <em>{t("accounts.serverBitbucket")}</em> <input bind:value={host} placeholder={p.defaultHost} /></label>
              {#if isCloud(host)}
                <label>{t("accounts.atlassianEmail")} <input bind:value={login} placeholder="you@example.com" /></label>
              {/if}
            {/if}
            {#if p.id === "jira"}
              <label>{t("accounts.site")} <em>{t("accounts.siteHint")}</em> <input bind:value={host} placeholder="yourcompany.atlassian.net" /></label>
              {#if jiraCloud(host)}
                <label>{t("accounts.atlassianEmail")} <input bind:value={login} placeholder="you@example.com" /></label>
              {/if}
            {/if}
            {#if p.id === "azure"}
              <label>{t("accounts.orgs")} <em>{t("accounts.orgsHint")}</em> <input bind:value={orgs} placeholder="contoso, fabrikam" /></label>
            {/if}
            <label>{p.tokenName} <input type="password" bind:value={token} autocomplete="off" /></label>
            <div class="muted small">
              {p.id === "bitbucket" && !isCloud(host)
                ? t("accounts.bitbucketServerHelp")
                : p.id === "jira" && host.trim() && !jiraCloud(host)
                  ? t("accounts.jiraServerHelp")
                  : p.tokenHelp}
              <button class="link" onclick={() => openUrl(p.id === "jira" && host.trim() && !jiraCloud(host) ? `${host.includes("://") ? host.trim().replace(/\/+$/, "") : `https://${host.trim()}`}/secure/ViewProfile.jspa?selectedTab=com.atlassian.pats.pats-plugin:jira-user-personal-access-tokens` : p.id === "bitbucket" && !isCloud(host) ? `${host.includes("://") ? host.trim().replace(/\/+$/, "") : `https://${host.trim()}`}/plugins/servlet/access-tokens/manage` : p.tokenUrl(host.trim(), orgs.split(/[,\s]+/)[0] ?? ""))}
                >{t("accounts.createToken")}</button
              >
            </div>
            <div class="row">
              <button class="primary" onclick={() => connectToken(p)} disabled={busy || !token.trim()}>
                {busy ? t("common.checking") : t("accounts.connect")}
              </button>
              <button onclick={() => (open = null)}>{t("common.cancel")}</button>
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
</style>
