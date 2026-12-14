# Profiles and open-source readiness — design

Date: 2026-12-14 · Status: approved in conversation

## Why

RepoDeck is going to be open-sourced. Two things stand in the way:

1. The code carries the author's personal setup (scan root, bundle identifier, test paths).
2. "Profiles" (which identity and GitHub account a repo uses) only exist as hand-edited
   `includeIf` blocks. GitKraken users expect to manage profiles in the app.

## Goals

- No personal data in the code. A new user picks their own folders on first run.
- A Profiles page that lists, creates, edits and deletes profiles.
- Each repo shows which profile it uses; the repo list can filter by profile.
- Clicking the identity in the repo toolbar opens that profile.

## Non-goals

- Storing, reading or prompting for passwords/tokens. Login stays in the terminal / OS keychain.
- Switching a "current profile" globally (GitKraken style).
- Writing per-repo config (`.git/config`).
- Supporting `includeIf "onbranch:"` or `hasconfig:` conditions (shown read-only if present).

## Anti-goals (would be a failure even if it works)

- Silently rewriting or reformatting the user's `~/.gitconfig`.
- Losing a config file without a backup.
- Committing as the wrong identity because of something the app did.

## Approaches considered

| Approach | Trade-off | Verdict |
|---|---|---|
| **Manage git `includeIf "gitdir:"` entries** | Git-native, also applies in the terminal and to new clones; needs careful config editing | **Chosen** |
| Switch a global identity in the app | Easy to forget to switch back; changes the terminal too | Rejected |
| Write `user.*` into each repo's `.git/config` | Touches every repo, new clones get nothing | Rejected |

## Design

### Model

A **profile** = one `[includeIf "gitdir:<folder>/"] path = <file>` entry (or several entries
sharing the same file) plus that file's contents:

- `id`: the included file path (e.g. `~/.gitconfig-work`) — stable key
- `label`: derived from the file name (`work`), editable as the file name on create
- `userName`, `userEmail`: `user.name` / `user.email` in the file
- `githubUser`: `credential.https://github.com.username` in the file
- `folders`: every `gitdir:` pattern pointing at the file
- `writable`: whether the app can write the file
- plus a read-only **Default** profile = global `user.name` / `user.email` / github username

Other conditions (`gitdir/i:`, `onbranch:`, …) are listed read-only with their raw text.

### Reading

- `git config --global --show-origin --get-regexp '^includeif\.'` → entries (condition + path).
  Paths starting with `~/` are expanded for reading.
- For each file: `git config --file <file> --get user.name` etc.
- Which profile a repo uses: the existing `git config --show-origin --get user.email` origin,
  matched against profile files.

### Writing

Always through `git config` (never hand-edited text), after copying the file to
`<file>.repodeck-bak` (one rolling backup per file, plus `~/.gitconfig.repodeck-bak`).

- Create: write the new file with `git config --file`, then
  `git config --global --add includeIf.gitdir:<folder>/.path <file>` per folder.
  Folder patterns always get a trailing `/`.
- Edit: `git config --file <file> user.name …`; empty values `--unset`.
  Folder changes: `--unset` the removed `includeIf.gitdir:<f>/.path`, `--add` new ones.
- Delete: unset all its includeIf entries; the file itself is left in place (reported to the user).
- Permission errors (e.g. root-owned file) surface with the exact `sudo chown` command to run.

### UI

- Settings dialog gains tabs: **Folders** (existing) and **Profiles**.
- Profiles tab: list on the left, editor on the right (label, commit name, email,
  GitHub username, folders with add/remove via folder picker). Save / Delete.
  A note explains GitHub login happens once in the terminal; no token fields.
- Repo list: small profile badge per repo; a profile filter dropdown at the top.
- Repo toolbar identity chip: click opens Settings → Profiles on that profile.

### Open-source clean-up

- Default `roots` empty; first run shows a "Choose folders to scan" screen.
- Bundle identifier `dev.repodeck.app`, product name RepoDeck.
- `tests/real_repos.rs` skips unless `REPO_DECK_ROOT` is set.
- README: profiles section; no personal paths.

## Left to the builder

Exact component split, styling, and test granularity.
