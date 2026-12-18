<p align="center">
  <picture>
    <source srcset="assets/logo/logo-dark.png" media="(prefers-color-scheme: dark)">
    <img src="assets/logo/logo.png" alt="RepoDeck" width="120">
  </picture>
</p>

<h1 align="center">RepoDeck</h1>

<p align="center">
  A lightweight GitKraken-style desktop app for managing many local git repos.<br>
  macOS and Windows.
</p>

<p align="center">
  <a href="https://github.com/tdjunwei/repodeck/releases/latest"><strong>Download</strong></a> ·
  <a href="#quick-start">Quick start</a> ·
  <a href="#using-repodeck">Guide</a> ·
  <a href="#settings">Settings</a> ·
  <a href="CHANGELOG.md">Changelog</a>
</p>

<p align="center">
  <img src="docs/media/repodeck-demo.gif" alt="RepoDeck demo: open a repo, read a diff, commit, rebase by dragging a branch, choose how to push when the remote differs, view a pull request, open a profile, decide whether to trust a repo" width="100%">
  <br><sub><a href="docs/media/repodeck-demo.mp4?raw=true">Download the full-quality video</a> (59 seconds, 3.6 MB). The repos and people shown are made up.</sub>
</p>

- **Every repo in one list**, with its branch, changes, and commits ahead or behind.
- **Commit graph** with search, commit details and full-width diffs.
- **Drag a branch onto another** to fast-forward, merge, rebase, push, reset or open a pull request.
- **Pull and push that ask** when both sides have new commits: merge, rebase, or a force push that overwrites
  only what you were shown.
- **Commit panel** with staging, amend, and optional AI commit messages and reviews.
- **Pull requests** on GitHub and merge requests on GitLab, without leaving the app.
- **Profiles**: the right name, email and account for each folder.
- **Agents**: see what Claude Code and Codex are doing in each worktree.
- **Trust**: a repo's own hooks and programs don't run until you allow it.
- **Five languages**: English, 简体中文, 繁體中文, 日本語 and 한국어.

Built with Tauri 2 (Rust) and Svelte 5. Git work is done by your own `git`, so `includeIf` identities,
Keychain credentials, LFS and (once you trust the repo) hooks behave exactly as in the terminal.

<picture>
  <source srcset="docs/media/overview.webp" media="(prefers-color-scheme: dark)">
  <img src="docs/media/overview-light.webp" alt="The main window: repo list, branches, commit graph and commit details">
</picture>

## Install

You need `git` on your PATH. On Windows, install [Git for Windows](https://git-scm.com/download/win).

Download from the [latest release](https://github.com/tdjunwei/repodeck/releases/latest):

| System | File |
| --- | --- |
| macOS (Apple silicon and Intel) | `RepoDeck_<version>_universal.dmg` |
| Windows 10/11 | `RepoDeck_<version>_x64-setup.exe` (or the `.msi`) |

The builds are not code-signed yet, so the first start needs one extra step:

- **macOS**: try to open the app once, then go to System Settings → Privacy & Security and click
  **Open Anyway**. On macOS 14 and older, you can right-click the app and choose **Open** instead.
- **Windows**: in the SmartScreen window, click **More info** → **Run anyway**.

RepoDeck checks for a new version shortly after it starts. **What's new** shows its changes, and
**Install & restart** installs it.

## Quick start

1. **Choose your folders.** On first start, click **Choose folders…** and pick the folders that hold your
   repos, for example `~/code`. RepoDeck finds the repos inside, up to 3 levels deep.
2. **Open a repo.** Click it in the list. Click its star to pin it to the top.
3. **Connect an account** (optional). Go to Settings → Profiles, pick a profile, and click
   **Sign in with browser** next to GitHub or GitLab. This is for pull requests and for listing your
   repositories when you clone.
4. **Set up AI** (optional). If Claude Code or Codex is installed and signed in, RepoDeck uses it.
   Otherwise add an API key in Settings → AI.

## Using RepoDeck

### Find and group repos

Each repo shows its branch and, when there are any, `●` changed files, `↑` commits to push and `↓` commits
to pull. Tick **Only with changes** to hide the rest, or group the list by folder, by profile, or into your
own groups. **Clone**, **Init** and **Open** at the top add more repos. **Fetch all** fetches every repo.

Some repos bring programs of their own: hooks, or settings that name a program. RepoDeck lists what it found and
asks whether you **trust** the repo before anything of it runs. Don't trust a folder you got from someone you don't know.
The first push to a folder on this computer, not to a site, asks too, because hooks in that folder would run.
You can trust one repo or everything in its folder, and take it back in Settings → Folders.

![The question whether to trust a repo, with the programs its settings name](docs/media/trust.webp)

### Read the history

Click a commit to see its message and files, then click a file to see its diff. Press `Esc` to go back.
Hover a commit to read its full message.

![A file's diff next to the commit's details](docs/media/diff.webp)

- Above the diff, **History** lists the commits that changed the file, also from before it was renamed, and
  **Blame** shows who last changed each line. Click a name there to go to its commit.
- Press `⌘F` / `Ctrl+F` to search by message, author, SHA or date.
- Right-click a commit to cherry-pick, revert, reset, tag, create a worktree or save it as a patch.

### Work with branches

Double-click a branch to check it out. Drag one branch onto another to see what you can do with the two.
For example, drag `feature` onto `main` to merge `feature` into `main` (this checks out `main`), rebase
`feature` onto `main`, or start a pull request from `feature` to `main`.

![The menu shown after dropping a feature branch on main](docs/media/drag-menu.webp)

### When a branch and its remote differ

If both have commits the other doesn't, **Pull** asks whether to merge or rebase, once or always for that repo
(if you have already set this in git, it doesn't ask). **Push** shows the commits on
each side and offers to pull first or to force push. A force push replaces only what you were shown: if someone
pushed in the meantime, it stops.

![The push dialog with the commits on each side and the choices](docs/media/push-diverged.webp)

### Resolve conflicts

When a merge, rebase, cherry-pick or revert stops on a conflict, fix the files in your editor, click
**Mark resolved** next to each one, then **Continue**. **Abort** goes back to where you started.

### Commit

Select the **// WIP** row to see your changes. Stage all of them, or tick the files you want, then write a
message and commit. **& Push** commits and pushes in one go. **AI** drafts the message from the staged
changes, and **AI review** checks them for problems.

![The commit panel with staged files and an AI-drafted message](docs/media/commit.webp)

### Pull requests

The branch panel lists the repo's open pull requests (merge requests on GitLab). Click one to read it in
place of the graph, with its checks, files and conversation, and to comment, check it out, merge or close it. Press
`Esc` to go back. The **+** button creates a new one; type part of a branch's name to find it.

![A pull request with its checks, files and conversation](docs/media/pull-request.webp)

![A new pull request: typing part of a branch's name lists the ones that match](docs/media/new-pull-request.webp)

### Agents, stashes, worktrees and tags

These have their own sections in the branch panel:

- **Agents** shows the Claude Code and Codex sessions in each worktree: working, needs you, your turn or
  ended. Start or resume one and it opens in your terminal.
- **Stashes**: click one to see its changes, then pop, apply or delete it.
- **Worktrees**: add, open or remove one.
- **Tags & releases**: jump to a tag's commit or read the notes of a GitHub release.

### Keyboard shortcuts

| Action | macOS | Windows |
| --- | --- | --- |
| Search the history | `⌘F` | `Ctrl+F` |
| Copy the selected branch's name | `⌘C` | `Ctrl+C` |
| Refresh | `⌘R` or `F5` | `Ctrl+R` or `F5` |
| Show or hide the repo list | `⌘\` | `Ctrl+\` |
| Settings | `⌘,` | `Ctrl+,` |
| Close a diff or dialog | `Esc` | `Esc` |

## Settings

Open Settings with the gear button.

### Folders

![Settings, Folders tab](docs/media/settings-folders.webp)

| Setting | What it does | Default |
| --- | --- | --- |
| Folders to scan | Where RepoDeck looks for repos | chosen on first start |
| Scan depth | How many folder levels to search (1–6) | 3 |
| Language | Follows your system, or pick English, 简体中文, 繁體中文, 日本語 or 한국어. Changes at once; git's own output stays as it is | System |
| Text size | Size of the text and interface (85–120%) | 100% |
| Repo list shows | All repos, or only the current profile's | All repos |
| Switch `gh` with the profile | Also changes the GitHub account `gh` uses in your terminal | off |
| Authors' pictures | Loads them from GitHub and Gravatar, using a hash of each author's email | on |
| Ask before discarding | Discarded changes can't be recovered | on |
| Trusted to run their own programs and hooks | The repos and folders you trust, once there are any. **Remove** takes it back | none |
| Commits loaded in the graph | Raise it to see and search older history (100–20,000) | 1,500 |

### Profiles

A profile decides who you commit as in a folder, and which accounts RepoDeck uses there.

![Settings, Profiles tab](docs/media/settings-profiles.webp)

To keep work and personal repos apart:

1. Click **+ New profile**.
2. Enter the name and email for your commits.
3. Add the folders it applies to, for example `~/code/work`. Every repo inside uses this profile,
   including ones you clone later.
4. Save, then connect the profile's accounts.

The toolbar of each repo shows who you commit as. Click it to edit that profile.

<details>
<summary>How profiles are stored</summary>

RepoDeck manages git's own
[`includeIf`](https://git-scm.com/docs/git-config#_conditional_includes) entries, so profiles also work in
the terminal:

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

RepoDeck:

- writes only through `git config`, and copies each file to `<file>.repodeck-bak` before changing it;
- always adds the trailing `/` that `gitdir:` needs to match a folder;
- shows other conditions (`onbranch:`, `gitdir/i:` …) read-only;
- shows the default identity from `~/.gitconfig` read-only.

</details>

### Accounts

Accounts belong to a profile. Connect GitHub or GitLab (gitlab.com) in one of three ways:

- **Sign in with browser**: RepoDeck shows a short code and you approve it on the real site.
- **Use gh / glab**: RepoDeck uses the account already signed in to that command-line tool.
- **Use token**: paste a personal access token.

Tokens that RepoDeck saves are kept only in the macOS Keychain or Windows Credential Manager. RepoDeck uses
your accounts for its own fetch, pull, push and clone. An account can also have its own **SSH key** for SSH
remotes; your `~/.ssh/config` is not changed.

Cloning, fetching, pulling and pushing work with any git remote, using your normal git credentials.

### AI

AI is optional and only makes suggestions: nothing is committed, pushed or posted until you press the button.

![Settings, AI tab](docs/media/settings-ai.webp)

- **Use**: Claude Code, Codex, or an Anthropic or OpenAI API key. *Automatic* takes the first one available.
- **Model**: leave it empty for the provider's default. OpenAI needs a model name.
- **AI per profile**: turn it off for a profile and nothing from its repos is sent.
- **Also never send**: file patterns to leave out. Files such as `.env`, keys and certificates are always
  left out.

Click **Test** to check that it works.

### Where settings are stored

- macOS: `~/Library/Application Support/dev.repodeck.app/settings.json`
- Windows: `%APPDATA%\dev.repodeck.app\settings.json`

## Develop

You need Node 22.17 or newer, pnpm 10, stable Rust and the
[Tauri prerequisites](https://tauri.app/start/prerequisites/) for your system.

```bash
pnpm install
pnpm tauri dev
```

Run the checks:

```bash
pnpm check                                  # types
pnpm test                                   # frontend logic (vitest)
cd src-tauri && cargo test                  # parsers and graph layout
cd src-tauri && cargo test --release --test real_repos -- --ignored --nocapture   # smoke test on local repos
```

Build the macOS app into `src-tauri/target/release/bundle/macos/RepoDeck.app`:

```bash
pnpm build:local
```

## License

[MIT](LICENSE)
