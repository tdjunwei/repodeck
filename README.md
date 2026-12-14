# RepoDeck

A lightweight GitKraken-style desktop app for managing many local git repos.

- **Overview**: every repo under the configured folders, with branch, changes, ahead/behind.
- **Repo view**: commit graph, commit details, changed files and diffs (diff fills the window).
- **Drag a branch onto another branch** for fast-forward, merge, rebase, push to its remote, reset, or a pull request.
- **Basics**: fetch, pull, push, checkout, create/delete branches, open in VS Code / Terminal / Finder.

Built with Tauri 2 (Rust) and Svelte 5. Git work is done by the system `git` binary, so
`includeIf` identities, Keychain credentials, hooks and LFS behave exactly as in the terminal.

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

Folders to scan, scan depth and how many commits the graph loads are set in the app (⚙).
They are stored in `~/Library/Application Support/com.junwei.repodeck/settings.json`.
