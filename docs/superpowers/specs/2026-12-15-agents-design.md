# Agents view

## Why
See which coding agents (Claude Code, Codex) work in a repo's worktrees and what each is doing,
and start or resume one there, like GitKraken's Agents view. Chosen approach: detect sessions and
start agents in the user's own terminal (no terminal inside RepoDeck).

## How it works
- Sessions: Claude Code `~/.claude/projects/*/*.jsonl` and Codex `~/.codex/sessions/**/rollout-*.jsonl`
  touched in the last 12 hours. Only the start and the last 256 KB of a file are read, and parsed
  files are cached by size and time. A session belongs to the deepest worktree holding the folder
  it last worked in (each line records its `cwd`; the project folder name is not reliable).
- Running: `lsof` lists `claude` / `codex` processes and their folders; each process marks the
  newest session of its tool in that folder as running. Without a process list (Windows), a session
  counts as running while it was active in the last 10 minutes.
- State: Working (thinking or running tools); Needs you? (a tool call unanswered for 20 s, usually an
  approval prompt); Your turn (the agent finished its turn); Ended (no process).
- Start / resume: Terminal (macOS, through a `.command` file, so no automation permission), Windows
  Terminal or cmd, or x-terminal-emulator, in the worktree, running `claude` / `codex`, or
  `claude --resume <id>` / `codex resume <id>`. The shell stays open afterwards.
- Branch panel section "Agents", grouped by worktree, refreshed every 3 s while open and visible.
- Read-only towards the agents: nothing is written into their sessions.

## Left for later
An embedded terminal (agents running inside RepoDeck), Cursor CLI, and jumping to the terminal
window that runs a session.
