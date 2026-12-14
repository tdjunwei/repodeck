# Profile-owned Accounts Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:executing-plans. Steps use checkbox syntax.

**Goal:** Make connections belong to profiles, add a current-profile switcher, and pick accounts by the repo's profile.
**Spec:** `docs/superpowers/specs/2026-12-14-accounts-design.md` (Revision 2)

## Global Constraints
- Connection id = `<profile id>|<host>/<username>`; Keychain key stays `<host>/<username>`.
- Default profile id = the global config path; Default is never written to.
- Everything from Revision 1 about secrets and helpers still holds.

## Review Focus
- Push from a repo whose profile differs from the switcher → the repo's profile account is used (test Task 2).
- Disconnect in one profile keeps a secret still used by another profile (test Task 1).
- Repo with a repo-local user.email (not a profile) → RepoDeck adds nothing (test Task 2).
- gh signed in to several accounts → the chosen one is recorded and used (test Task 3).

### Task 1: Model + service
- `Connection.profile: String`; ids; `service::connect_*(…, profile)`; writes `credential.https://<host>.username` to the profile file (not Default); `disconnect` keeps a shared secret. Tests.

### Task 2: Account choice by repo profile
- `choose_for_repo(conns, profile_id, host) -> Option<&Connection>`; `network_options` uses the repo's profile (origin of user.email). Clone check uses `Connection.profile`. Tests.

### Task 3: gh / glab accounts
- `parse_gh_accounts(status_output)`; `cli_accounts(provider) -> Vec<String>`; `connect_cli(provider, profile, username)`; `gh_switch(username)`. Tests for the parser.

### Task 4: UI
- Settings: `currentProfile`, `listScope`, `switchGhWithProfile`. Switcher in the sidebar; list filter; Profiles page gets the accounts section (AccountsPanel with a `profile` prop); Accounts tab removed; Clone dialog sources = current profile's connections, destination = its folder. `pnpm check`, tests, build, look.
