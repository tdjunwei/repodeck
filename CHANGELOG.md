# Changelog

## Unreleased

### Fixed
- The diff of a file that was only renamed says so, with its earlier name; it spoke of a binary file or a mode change.
- A file renamed but not committed yet is shown as renamed, with only what changed in it; it looked like a new file.

## 0.4.12 — 2026-12-31

### Added
- **History** and **Blame** above a file's diff: the commits that changed the file, also under its earlier names,
  each with its diff; and who last changed each line. Both lead to the commit.

### Fixed
- Windows: the installers of earlier updates no longer pile up in the temporary folder.
- When a remote branch is dragged onto a local one, the pull request in the menu goes from the dragged branch
  into the one it is dropped on, like the merge; it went the other way.
- A repo whose own settings name a list of authors that never ends (`mailmap.file`) no longer keeps RepoDeck waiting.

## 0.4.11 — 2026-12-17

### Changed
- Dragging a branch onto another one merges the dragged branch into the one it is dropped on, as in GitKraken;
  it was the other way round. **Fast-forward** moves the one it is dropped on too. It needn't be checked out
  first: **Merge** checks it out, and goes back when git refuses to start. **Reset** is in a submenu.
- The menu says when a branch that was never pushed is pushed for its pull request.
- When git refuses a merge or fast-forward started by dragging, the message first says why in plain words. Pushing
  to another branch asks with **Push** and **Cancel**, a hard reset with **Reset** and **Cancel**.

### Fixed
- Windows: in dropdown lists the names line up in every language, the chosen one stays marked, and long lists
  have a slim scroll bar without arrows.
- A width you set for the branch panel is kept in a narrow window too.

## 0.4.10 — 2026-12-17

### Added
- **What's new** next to **Install & restart** shows what a new version changes.

### Fixed
- In a window of the usual size or smaller, the commit messages were pushed out of view. The branch and graph
  columns, the details and the branch panel make room now. A width you set yourself stays.
- The counts above the repo list fit on one line, and the branch above the changed files is shown in full,
  or on up to three lines when it is long. The number of changed files no longer runs into **Path** / **Tree**.
- Windows: dropdown lists look like the rest of the app, in light and dark, not like plain grey boxes.
- The description of a new pull request, the comment box on a pull request and the patterns in Settings → AI look
  like the other text boxes; they were plain grey ones.

## 0.4.9 — 2026-12-16

### Changed
- The settings window keeps one size and place on every tab, and the tabs glide from one to the next. In
  **Folders**, **Cancel** and **Save & rescan** stay in view while you scroll.
- A pull request opens large, in place of the graph, and its description and comments are laid out: headings,
  lists, tables, code and links. Pictures are shown as links, so nothing is loaded from other sites. `Esc` goes back.
- Branches for a new pull request or worktree are found by typing part of the name.
- Colours are easier to read, in the light theme above all: green, red, orange and blue text, grey notes and
  white text on buttons.

### Security
- The question whether to trust a repo could be bypassed by a repo that was copied or unpacked with its `.git`
  folder: through its hooks folder, a hook that looked like Git LFS's, its submodules, links inside `.git`, the
  folder it pushes to, an unfinished rebase, and several settings. All of these are asked about now. A plain
  `git clone` never brings any of them along. The first push to a folder on this computer, not to a site, asks too.
- **Show in Finder** on a repo whose folder is named like an app (`x.app`) started it; now it only shows it.
- The window can't be taken to a website, for example by a link dropped on it.
- A name and password in a repo's address are left out of messages.

### Fixed
- After a switch, the branch panel marks the right branch at once, and double-clicking the one you just left
  works. The list no longer waits for the name you commit with to be read.
- On a very busy computer a repo is no longer taken for one that isn't trusted, and a repo whose settings
  can't be read no longer holds up every refresh in a row.
- A new worktree for a branch with a name in Chinese, Japanese or Korean gets a folder with that name, not "-".
- A comment you are writing stays with its pull request; after opening another one it could be posted there.
  It is also kept when posting fails.
- Windows: when a profile's file can't be written, the message says what to do there instead of naming a Mac command.
- The **Refresh** button also reloads the open repo's history, branches and name, as ⌘R / Ctrl+R does.
- A long folder path in a profile is shown in full; part of it could be cut off in the middle.
- What you type while a profile is being saved stays, in that profile or in another one you opened meanwhile.
  Saving is also faster, most of all on Windows. When it fails after you left the profile, a message says so.

## 0.4.8 — 2026-12-16

### Changed
- Questions such as "Discard the changes?" are asked in RepoDeck's own window. When something could be lost,
  Enter means no; the system's question box took it for yes.
- The branch panel starts a little wider, so its section titles fit. A width you set yourself stays.

### Fixed
- The code and the Cancel button of a browser sign-in are still there after you open another profile or
  close the settings while it waits, from the moment you start it. When it is declined or runs out
  meanwhile, a message says so.
- Opening a repo shows what other programs changed in it while another one was open.
- Error messages on screen follow when you change the language.
- A long folder path no longer pushes **Remove** out of the settings.
- Windows: tips show Ctrl instead of ⌘, and Chinese and Japanese text in diffs uses a modern font.

## 0.4.7 — 2026-12-15

### Added
- A button to copy the code of a browser sign-in. It says so when the code couldn't be copied.

### Fixed
- Signing in with the browser: the code goes away and the account shows as connected once you approve it.
  Before, RepoDeck kept waiting although the account was connected. When you decline, or the code runs out,
  it says so right away.
- The browser sign-in no longer gets stuck when the code can't be copied, and one that was cancelled stops
  asking in the background.
- Opening another profile while a browser sign-in waits no longer connects the account to that profile.

## 0.4.6 — 2026-12-15

### Added
- RepoDeck speaks English, Simplified Chinese, Traditional Chinese, Japanese and Korean: the window, the
  macOS menu bar, the questions it asks and its own error messages. It follows the system's language;
  pick another under Settings → Folders → Language, and it changes at once. What git says, commit
  messages, branch names and AI text stay as they are.

### Fixed
- The card shown when hovering a commit opens again when you move from one commit to the next (since 0.4.5
  it only did after leaving the list). Near the window's right edge it opens beside the pointer instead
  of under it.
- The settings fit a low window: they scroll instead of running off the screen.

## 0.4.5 — 2026-12-15

### Added
- When a push is refused because the remote branch has other commits, RepoDeck shows what each side has
  and lets you pull with a merge or a rebase and push, or force push. A force push only replaces the
  commits you were shown: if anyone pushed meanwhile, nothing is overwritten. Commits of others that
  would be lost need a separate tick; older versions of your own (after an amend or rebase) don't.
  If a rebase would drop a commit message you changed, the dialog says so first.
- When a pull finds new commits on both sides, choose between merge and rebase, once or always for
  that repo. If you have set git to one of them, that is used without asking (what Git for Windows comes
  set to doesn't count).
- Conflicted files have a **Mark resolved** button (it checks for leftover conflict markers), so a merge,
  rebase, cherry-pick or revert can be finished without a terminal.

### Changed
- Switching repos starts each one fresh: the branch filter and the history search don't carry over.

### Fixed
- Commit & Push pushes the repo it committed in, even when you open another one before a slow commit hook
  is done. Before, it pushed the other repo.
- Switching repos quickly no longer shows one repo's history and branches under another repo's name.
- A big file's diff no longer replaces the diff of the file you clicked after it.
- Commit hooks find the tools your shell finds (node from nvm, volta, pyenv and so on) when RepoDeck was
  opened from the Dock or Finder. Claude Code and Codex are found the same way.
- Merging a pull request merges the commits you were looking at; if more were pushed since, it stops.
- A crash while saving can't lose your settings: the previous ones are kept and used.
- Continuing a cherry-pick or revert whose conflict was resolved to "no change" finishes it.
- Saving the settings no longer unpins repos you added by hand.
- The card shown when hovering a commit stays open when you move the pointer onto it, and a long message
  scrolls.
- A file that is both staged and unstaged counts as one change; diffs have no extra last line.
- Git errors show the command without RepoDeck's internal options.
- Reading a repo's status starts git once instead of five times when nothing in its settings changed, which
  is felt most on Windows.

### Security
- RepoDeck asks before it touches a repo that brings programs of its own. One whose settings name programs
  isn't even looked into until you trust it: before, an unpacked folder made for the purpose could run a
  program as soon as it was in a scanned folder. One with hooks can be read, and asks at the first change.
  Cloned repos have neither by themselves. Trust a repo or a whole folder; take it back in Settings → Folders.
- A pull request template that is a link to a file outside the repo is ignored. Its text, possibly a
  private file's, went to the AI and into the description.
- AI features don't start programs named in a repo's settings, and Codex gets no tools: it can't run
  commands or read files, whatever a diff tells it.
- An author's name with control characters can't fake other commits, authors or branch labels.
- A repo that can't be read no longer holds up the list, and very large new files aren't loaded.
- A remote's address can't point RepoDeck's requests at other parts of the host's API.

## 0.4.4 — 2026-12-15

### Added
- ⌘C / Ctrl+C on a selected branch copies its name; copying a branch name now confirms it.

### Changed
- The checked-out branch stands out: a solid blue label in the branch panel (with a beacon) and the graph.
  A branch shimmers while it is being checked out and lights up when it becomes the current one.

### Fixed
- Double-clicking a branch no longer selects its name as text.
- Discarding, staging or unstaging a file with brackets or a star in its name, such as `[id].ts`, no
  longer touches other files that the name happens to match. Discarding could delete their changes.
- Deleting, popping or applying a stash acts on the stash you picked, even when another program has
  stashed something since.
- Discarding or unstaging a renamed file brings the old file back too.
- Checking out a pull request again brings its latest version.
- Fetch uses the right account for each remote, and one failing remote doesn't stop the others. Pull
  and push use the branch's own remote.

### Security
- Finding, opening and reading a repo no longer starts programs named in that repo's own config.
- Accounts' tokens are only sent over HTTPS (except to a server connected over plain HTTP) and only to
  their own host.
- Branch names can't be read as git options, and on Windows a folder's name can't run commands.
- The window has a content security policy: only RepoDeck's own scripts run.

## 0.4.3 — 2026-12-15

### Fixed
- A new folder lists its files in the commit panel instead of showing as one row, so you can view,
  stage or discard them one by one (with more than 300 new files, new folders still show as one row).

## 0.4.2 — 2026-12-15

### Added
- Double-click a branch label in the history graph to check it out.

### Fixed
- Windows: 0.4.1 didn't build; this release brings the 0.4.1 changes to Windows too.
- Branch labels in the graph no longer show a tooltip on top of the hover card.

## 0.4.1 — 2026-12-15

### Added
- Agents: the branch panel shows Claude Code and Codex sessions in each worktree and what they are
  doing (working, needs you, your turn, ended); start one or resume a session in Terminal.
- Right-click a commit: cherry pick, rebase onto it, reset (soft / mixed / hard), create a worktree,
  create a tag or annotated tag, save as patch, copy the commit's link on origin.
- Click a stash to see its changes (including new files) and pop, apply or delete it there.
- Tick files in the commit panel to stage, unstage or discard just those.
- Typing in the branch filter offers to search the history for the same text.

### Changed
- Changes in the open repo show within a moment (the folder is watched) instead of after a refresh.
- New files show a green +; Stage buttons are green and discard buttons red.
- One hover card in the history (no extra tooltip); clearer close buttons in dialogs.

### Fixed
- Popping a stash that conflicts reports the conflict and keeps the stash, instead of a confusing
  "could not write index".

## 0.4.0 — 2026-12-15

### Added
- Commit panel: stage / unstage files or everything, commit, amend, commit and push.
- AI help (Claude Code, Codex, or an Anthropic / OpenAI key): commit messages in the repo's own style,
  pull request title and description, code review of staged changes or a pull request (optionally
  posted as a comment). Secrets files are never sent; AI can be turned off per profile.
- Pull requests in the app: list, details (checks, files, conversation), create, merge, close, comment,
  check out.
- GitLab merge requests (gitlab.com and self-managed) in the same panel. Creating and merging needs
  the `api` scope: reconnect GitLab accounts made before this version.
- History search (⌘F / Ctrl+F or the Search button): message, author, SHA, author list and a range
  of days; matches stand out (or show alone) and Enter steps through them.
- Changed files as paths or as a folder tree, sorted by path, file name or status (remembered).
- Copy a commit's SHA from the detail pane; long commit messages fold with "Show more".
- Refresh with F5 or ⌘R / Ctrl+R (also View → Refresh on macOS).
- Settings: turn off the question before discarding changes (on by default).
- Tags and GitHub releases in the branch panel; jump to a tag's commit; release notes.
- Settings… and Check for Updates… in the app menu.
- Revert a commit; edit a commit message right in the detail pane (with AI), including older commits.
- Stash and pop, worktrees (list, add, remove) in the branch panel.
- SSH keys per account: generate one or use your own, add it to GitHub / GitLab; git uses the
  account's key for SSH remotes without touching `~/.ssh/config`.
- Author pictures in the commit graph; hover a commit for its full message.
- "View changes" banner when the working directory has changes.
- The repo list folds into a narrow bar (⌘\ / Ctrl+\) with hover cards and a profile menu.
- Drag repos and group headers to reorder the repo list; the order is remembered.
- Text size setting (85–120%).
- New app icon and logo.

### Changed
- The Refresh button only spins when you refresh; refreshing on focus is silent.

### Fixed
- Accounts follow the folder's profile even when a repo sets its own commit email.

## 0.3.0 — 2026-12-14

### Added
- Clone (URL or your GitHub repositories via `gh`), Init and Open folder.
- Group the repo list by folder, by profile, or into your own groups (create, rename, reorder,
  drag repos in); pinned repos get their own highlighted section.
- Automatic updates from GitHub Releases, plus Settings → About → Check for updates.
- "Open pull request" works for GitLab, Bitbucket, Azure DevOps and Gitea-style hosts.
- Profiles can set a push username per hosting service, not only GitHub.
- Settings → Accounts: connect GitHub, GitLab, Bitbucket and Azure DevOps with browser sign-in
  (device flow), the local `gh` / `glab`, or a token. Used for the Clone dialog and for RepoDeck's own
  fetch / pull / push / clone. Tokens are stored in the Keychain only.

- Windows support (Credential Manager, Explorer / Windows Terminal, NSIS installer with updates).
- Accounts belong to profiles: each profile connects its own GitHub / GitLab / Bitbucket / Azure accounts
  (browser sign-in, gh / glab, or token). A profile switcher sits at the top of the repo list; Clone uses the
  current profile's accounts and folders, and an account only clones into its own profile's folders.
- Author pictures in the commit graph and commit details: GitHub's picture (read with the repo's profile
  account), Gravatar, or coloured initials; pictures can be turned off in Settings.
- Refresh (and switching back to RepoDeck) re-reads profiles and accounts changed outside the app.
- Pull / push use the account of the repo's own profile. Optional: switching profile also switches gh in Terminal;
  the repo list can show only the current profile's repos.

### Changed
- Expand / Collapse buttons use labelled chevron icons.

## 0.2.0 — 2026-12-14

### Added
- **Profiles** (Settings → Profiles): manage git `includeIf "gitdir:"` profiles: commit name and
  email, the GitHub account used for HTTPS pushes, and the folders each profile applies to.
  Writes go through `git config` only, with a `.repodeck-bak` backup first.
- Each repo shows the profile it commits with; the repo list can be filtered by profile.
- Clicking the identity in the repo toolbar opens that profile.
- First-run screen to choose which folders to scan.

### Changed
- The Default (global) identity is shown read-only.
- Folders containing git wildcard characters, or overlapping another profile's folders, are refused
  so a profile can't silently stop applying or take over another one.
- Bundle identifier is now `dev.repodeck.app`; settings live in
  `~/Library/Application Support/dev.repodeck.app/`.

### Fixed
- Repos whose profile file has a non-ASCII path now match their profile.

## 0.1.0 — 2026-12-14

First version: repo overview, commit graph, full-width diffs, drag a branch onto another for
fast-forward / merge / rebase / push / reset / pull request, fetch / pull / push, resizable panes,
collapsible groups, merged local/remote branch labels that unfold on hover.
