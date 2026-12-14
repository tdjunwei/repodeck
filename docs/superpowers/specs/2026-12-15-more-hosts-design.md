# More hosts and Jira (experimental, not announced)

## Why
The owner wants every integration GitKraken has. GitHub and GitLab are public; everything else is built
now but stays behind a hidden switch and is not mentioned in the README or changelog until released.

## Hidden switch
`Settings.experimental` (default false). Turned on in Settings → About by clicking the version number
five times (a toast says so; same again turns it off). While off, the UI offers only GitHub (github.com)
and GitLab (gitlab.com or a self-managed host); experimental connections already made keep working.

## Phases
1. GitHub Enterprise Server: a GitHub connection on any host. API base `https://<host>/api/v3`,
   device sign-in at `https://<host>/login/device/code` with the user's own OAuth app client ID,
   tokens as on github.com. Pull requests, releases, author pictures and SSH keys follow the
   repo's host. GitLab Self-Managed: same idea for merge requests (phase 2).
2. Merge requests / pull requests for GitLab (incl. self-managed), Bitbucket Cloud, Bitbucket Data
   Center, Azure DevOps: list, details, create, merge, close, comment.
3. Jira Cloud and Jira Data Center: connect with an API token / PAT, list issues assigned to me,
   create a branch from an issue (key in the branch name), show the issue for a branch.

## Phase 2 as built
- `src-tauri/src/pulls/`: one module per host (github, gitlab, bitbucket for Cloud and Data Center,
  azure) behind one set of commands; the UI is unchanged apart from names ("merge request", "!12").
- The host comes from the repo's own profile connection (`accounts::service::forge_for_repo`), so a
  Bitbucket connection on another host than bitbucket.org is Data Center (bearer HTTP access token).
- Not every host gives everything: Bitbucket Data Center and Azure give no line counts; Bitbucket
  Data Center merges with the repo's default strategy; Bitbucket Cloud and Azure keep no ref for
  pull requests from forks, so those can't be checked out; Azure's AI review diff is computed by git.
- GitLab merge requests are public with GitLab; Bitbucket and Azure stay behind the experimental switch
  (their accounts can only be added with it on).

## Phase 3 as built
- A Jira account is a connection like the git ones (provider `jira`), on a profile, behind the
  experimental switch. Cloud (`*.atlassian.net`): Atlassian email + API token. Data Center: personal
  access token (bearer), site URL with any port or context path.
- Jira accounts never answer for git (the credential helper leaves them out) and are not clone sources.
- Branch panel, "Jira issues": the open issues assigned to me (Cloud `/rest/api/3/search/jql`,
  Data Center `/rest/api/2/search`), plus the issue the current branch is named after.
- Issue pane: status, type, priority, people, description (v2 text), Open in Jira, and
  "Create branch…" with `bugfix/` or `feature/` + key + summary words (at most 60 characters).
- Read-only: RepoDeck never changes anything in Jira.
