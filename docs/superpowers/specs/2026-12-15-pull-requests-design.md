# Pull requests in RepoDeck (GitHub)

## Why
Dragging a branch to "PR" only opened the browser. The owner wants the pull-request work GitKraken
does inside the app: create, list, read and act on PRs without leaving RepoDeck.

## Scope (owner's choice)
- Create a PR in the app: base, head, title, description, draft.
- List the repo's open PRs.
- PR details and actions: description, checks, changed files, comments and reviews; add a comment;
  check out the PR's branch; merge (merge / squash / rebase); close; open on GitHub.
- GitHub only for now (github.com). GitLab / Bitbucket / Azure: later.

## Decisions
- Every call uses the account of the **repo's own profile** (same rule as pull/push); none connected →
  the panel says which profile to connect. Tokens never reach the frontend.
- Creating a PR from a branch with no upstream pushes it first (`push -u origin <branch>`), with the
  same account.
- Checkout: a branch of the same repo is fetched and switched to (tracking origin); a fork's PR is
  fetched as `pull/<n>/head` into a local branch `pr/<n>`.
- Descriptions and comments are shown as plain text (no HTML rendering of remote content).
- Merge asks for confirmation and offers the methods the repo allows; close asks too.
- The list shows in the branch panel; picking a PR shows its details where commit details go.
