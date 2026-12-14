# Commit panel and AI help (commit messages, PR text, code review)

## Why
RepoDeck can't commit yet, and the owner wants AI to write commit messages and PR text and to review
code. AI search across repos is out for now (GitHub code search limits).

## Owner's decisions
- Order: commit panel first, then AI; show both together.
- AI on by default for every profile (a per-profile switch turns it off).
- Commit messages follow the repo's own history (language, style).
- Add AI code review.

## Part A: commit panel (no AI)
- Selecting WIP shows Unstaged and Staged lists; stage / unstage one file or all; clicking a file opens
  its diff as today. Conflicted files are listed and can't be staged until resolved in an editor.
- Message: summary (warn past 72 characters) and description. Buttons: Commit, Amend (prefills the last
  message), Commit & Push. Empty summary or nothing staged → disabled (amend may have nothing staged).
- Identity, hooks and signing are git's own; RepoDeck adds no options to `git commit`.

## Part B: AI
- Providers: Claude Code CLI, Codex CLI (subscriptions, no key), Anthropic API, OpenAI API (key in the
  Keychain / Credential Manager). Settings → AI: provider, model (optional), detected CLIs, Test button,
  extra exclude patterns, per-profile switch (default on).
- CLIs run text-in / text-out: prompt on stdin, an empty temp folder as working directory, no tools
  (`claude -p --tools ""`, `codex exec --sandbox read-only`), no session saved.
- Never sent: `.env*`, `*.pem`, `*.key`, `id_rsa*`, `*.p12`, `*.keystore` and user patterns. Large diffs
  are cut to a size limit with per-file stats. The UI says what was sent.
- Commit message: staged diff + last 15 commit messages + branch → summary and body, filled into the box.
- PR text: commits base..head + diff stats + trimmed diff (+ the repo's PR template) → title and body.
- Code review: of the staged changes (commit panel) or of a PR (PR panel). Findings list
  (severity, file:line, explanation). For a PR, "Post as comment" posts one comment after confirmation.
- AI never commits, pushes, merges or posts on its own. No AI attribution or emoji in what it writes,
  no "Test Plan" section in PR text.
