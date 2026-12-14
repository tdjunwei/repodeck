# Hosting accounts (in-app sign-in) — design

Date: 2026-12-14 · Status: ready for owner approval

## Why

RepoDeck depends on `gh` (and nothing for other hosts) to list repos, and on the terminal to type a
token the first time an account pushes over HTTPS. A git client should let you connect GitHub,
GitLab, Bitbucket and Azure DevOps inside the app, like GitKraken's Integrations page, while
people who already use `gh` / `glab` can keep using them.

## Goals

- Connect accounts for GitHub, GitLab (gitlab.com and self-managed), Bitbucket Cloud and
  Azure DevOps from Settings → Accounts. Several accounts per host.
- Per host, choose how to authenticate: **sign in with the browser**, **use the local CLI**
  (`gh` / `glab`, no token touches RepoDeck), or **paste a token** where nothing better exists.
- Use the connection to list repos in the Clone dialog and to authenticate RepoDeck's own
  fetch / pull / push / clone without the terminal.
- The profile's per-host username decides which connected account a repo uses.

## Non-goals

- Changing how git behaves in the terminal. RepoDeck never edits the global credential helper.
- Pull-request creation through APIs (the browser page is enough for now).
- SSH key management.

## Anti-goals

- **Any OAuth client secret in the app or the repo.** It is open source; a shipped secret is public.
- Tokens on disk in plain text, in command lines, or in environment variables of child processes.
- A connection silently used for the wrong account.

## Sign-in methods per host (chosen for "secure without a secret")

| Host | Browser sign-in | Local CLI | Token |
|---|---|---|---|
| GitHub | **OAuth device flow** (OAuth App client ID, no secret) | `gh` | fine-grained PAT |
| GitLab.com | **OAuth device authorization grant** (non-confidential app, `device_code` grant) | `glab` | PAT |
| GitLab self-managed (17.9+) | device grant with the instance's own client ID | `glab` | PAT |
| Bitbucket Cloud | — Bitbucket Cloud requires a client secret for OAuth, so no secret-free browser flow exists | — no official CLI | **API token** (guided: opens the token page with the right scopes) |
| Azure DevOps | later: Microsoft Entra device code flow (needs an Entra app registration; the code keeps a slot for it) | — | **PAT** (first version) |

Device flow: RepoDeck shows a short code and opens the verification page; the user signs in on the
real site and types the code. RepoDeck never sees the password.

Client IDs are public identifiers and live in `src-tauri/src/accounts/clients.rs`; forks can
override them in settings. A later option for Bitbucket browser sign-in is a small token-exchange
service that holds the secret server-side; out of scope here.

## Storage

- Connection metadata (host, provider, username, method, scopes, expiry) in `settings.json`.
- Secrets (access token, refresh token) in the **macOS Keychain**, service `dev.repodeck.app`,
  account `<host>/<username>`. Never written anywhere else, never logged.
- GitLab and Entra tokens expire; RepoDeck refreshes them with the refresh token (public clients
  may refresh without a secret) shortly before use.

## How git gets the credentials

RepoDeck runs git with, for that one command only:

```
-c credential.helper= -c credential.helper=!'<RepoDeck binary>' credential
```

The RepoDeck binary, started with `credential get`, reads git's credential request on stdin,
picks the connection for `host` (+ `username` when git sends one, else the profile's username
for that host, else the only connection for that host), refreshes it if needed and prints
`username=` / `password=`. It starts no window. For "Local CLI" connections the helper is
`!gh auth git-credential` / `!glab auth git-credential` instead. With no connection for the host,
RepoDeck leaves git's normal helpers alone (the OS keychain keeps working).

Usernames on the wire: GitHub `x-access-token`, GitLab `oauth2` (OAuth) or the user (PAT),
Bitbucket `x-bitbucket-api-token-auth`, Azure DevOps the account name.

## Repo listing for Clone

GitHub `GET /user/repos`, GitLab `GET /api/v4/projects?membership=true`, Bitbucket
`GET /2.0/repositories?role=member`, Azure DevOps `GET {org}/_apis/git/repositories` for the
organizations the user names when connecting. CLI connections list through `gh api` / `glab api`.

## UI

Settings → **Accounts**: one card per provider (like GitKraken's Integrations): connected accounts
with avatar/username, "Connect" with the method picker, Disconnect (removes the Keychain entry).
The Clone dialog gets one tab per connected account. The repo toolbar shows which account a push
will use.

## User actions needed (cannot be automated)

- Register a GitHub OAuth App (device flow enabled) → client ID.
- Register a GitLab.com application (non-confidential, device_code grant) → application ID.
- (Later, not in this version) a Microsoft Entra app for Azure DevOps browser sign-in.

## Decisions by the owner

- Azure DevOps ships with PAT only; Entra browser sign-in comes when an Entra app is registered.
- The app is not Apple-signed for now. After each update macOS asks once whether RepoDeck may read
  its Keychain items; that prompt is accepted. A Developer ID can be added to the release workflow
  later.

## Decisions made after the builder check (author's calls)

- **Choosing the account.** Order: the username git sends → the profile's username for that host →
  the only connection for that host. With two or more connections and no profile username, the
  helper answers nothing, git falls back to its normal helpers, and the repo toolbar says
  "No account chosen for <host> — pick one in the profile". Never guess.
- **Azure DevOps organizations.** RepoDeck adds `-c credential.https://dev.azure.com.useHttpPath=true`
  so the helper sees the path and matches the organization stored on the connection. Organizations
  are editable on the connection later.
- **Helper process.** `main.rs` checks `argv[1] == "credential"` before starting Tauri and runs the
  helper with no window. The binary path is `std::env::current_exe()` read each time RepoDeck starts
  git, so moving or updating the app is fine.
- **CLI connections.** If `gh` / `glab` is missing or signed out, listing shows the error with the
  command to fix it; there is no silent fallback to stored tokens. An existing signed-in `gh` is
  detected and offered as a ready "GitHub (CLI)" connection.
- **Expired sessions.** Refresh happens in the helper and in the app, guarded by a lock file in the
  app config folder (GitLab and Entra rotate refresh tokens). If refresh fails, the helper answers
  nothing (git falls back) and the account card shows "Reconnect".
- **Profiles ↔ accounts.** The profile's per-host username is the only link. The profile editor
  offers connected usernames for that host and flags a username with no connection. Connecting an
  account never edits profiles.
- **Unconfigured client IDs.** The browser option is disabled with a short note until a client ID is
  set; CLI and token methods work regardless.
- **Self-managed GitLab.** The user enters the instance URL and, for browser sign-in, the client ID
  of an application registered on that instance; otherwise a PAT. Errors from the instance are shown
  as returned.
- **SSH remotes** are unaffected.

## Left to the builder

HTTP client choice, Keychain crate, exact UI layout, polling intervals within each provider's
limits, test structure (pure parsers and the credential protocol unit-tested; network calls behind
a trait with a fake).

---

## Revision 2 (2026-12-15): accounts belong to profiles

The owner found the global-accounts model wrong: switching profile must mean switching accounts.

- **Each connection belongs to one profile** (`Connection.profile` = the profile id: its config file
  path, the global config for Default). Connections are made from the profile's page in
  Settings → Profiles; the separate Accounts tab goes away.
- **Current profile switcher** at the top of the repo list. It scopes the Clone dialog (sources are the
  current profile's connections; destination starts in its folder). The existing rule stays: an
  account clones only into its own profile's folders (Default: anywhere not claimed by another profile).
- **Settings**: "Repo list shows: all repos / only the current profile's" and "Also switch the terminal's
  gh when switching profile" (`gh auth switch --hostname github.com --user <name>`; only when gh is
  signed in to that account).
- **Pull / push use the repo's own profile**, not the switcher: the profile git's includeIf gives the
  repo → that profile's single connection for the remote host. None or several → RepoDeck adds nothing
  and git uses the user's normal credentials.
- **Connecting writes the profile's push username** (`credential.https://<host>.username`) into that
  profile's file, so Terminal git in those folders asks for the same account. Not for Default, which
  stays read-only.
- Same account connected in two profiles shares one Keychain entry (`host/username`); disconnecting
  removes the secret only when no other profile still uses it.
- "Use gh / glab" lists every account the CLI is signed in to and the user picks one; delegation names
  that account.
