# RepoDeck

A lightweight GitKraken-style desktop app for managing many local git repos.

- **Overview**: every repo under the configured folders, with branch, changes, ahead/behind.
- **Repo view**: commit graph, commit details, changed files and diffs (diff fills the window).
- **Drag a branch onto another branch** for fast-forward, merge, rebase, push to its remote, reset, or a pull request.
- **Basics**: fetch, pull, push, checkout, create/delete branches, open in VS Code / Terminal / Finder.

Built with Tauri 2 (Rust) and Svelte 5. Git work is done by the system `git` binary, so
`includeIf` identities, Keychain credentials, hooks and LFS behave exactly as in the terminal.

## Hosting services

Cloning, fetching, pulling and pushing work with any git remote. "Open pull request" opens the right
page for GitHub, GitLab (including self-managed), Bitbucket and Azure DevOps; other hosts such as
Gitea or Forgejo get a GitHub-style compare page. The Clone dialog can list your GitHub repositories
through the GitHub CLI (`gh auth login`); for other services paste the clone URL.

## Updates

RepoDeck checks GitHub Releases for a newer version a few seconds after start and offers
"Install & restart". Settings → About checks on demand.

## Develop

```bash
pnpm install
pnpm tauri dev
```

## Test

```bash
pnpm test                                   # drop-menu logic (vitest)
cd src-tauri && cargo test                  # parsers and graph layout
cd src-tauri && cargo test --release --test real_repos -- --ignored --nocapture   # smoke test on local repos
```

## Build

```bash
pnpm tauri build --bundles app
```

The app is written to `src-tauri/target/release/bundle/macos/RepoDeck.app`.

## Settings

On first run RepoDeck asks which folders to scan. Folders, scan depth and how many commits the
graph loads can be changed later in Settings → Folders. They are stored in
`~/Library/Application Support/dev.repodeck.app/settings.json`.

## Profiles

A profile decides who commits in a folder: `user.name`, `user.email`, and optionally the username
git uses for HTTPS pushes on each hosting service (GitHub, GitLab, Bitbucket, Azure DevOps, your own
Gitea…). RepoDeck does not invent its own profile system: it manages git's
own [`includeIf`](https://git-scm.com/docs/git-config#_conditional_includes) entries, so every
profile also works in the terminal and for repos cloned later.

```ini
# ~/.gitconfig
[includeIf "gitdir:~/code/work/"]
    path = ~/.gitconfig-work

# ~/.gitconfig-work
[user]
    name = Your Name
    email = you@company.com
[credential "https://github.com"]
    username = your-work-github
[credential "https://gitlab.com"]
    username = your-work-gitlab
```

In Settings → Profiles you can create, edit and remove profiles. RepoDeck:

- writes only through `git config`, and copies each file to `<file>.repodeck-bak` before changing it;
- always adds the trailing `/` that `gitdir:` needs to match a folder;
- shows other conditions (`onbranch:`, `gitdir/i:` …) read-only;
- never reads, stores or asks for passwords or tokens. The first HTTPS push with a new account asks
  for a username and personal access token in Terminal; the OS keychain remembers it.

Each repo in the list shows its profile, and the toolbar shows who you commit as; click it to edit
that profile.
