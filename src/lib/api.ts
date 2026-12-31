import { t, backendText } from "./i18n/index.svelte";
import { invoke as call } from "@tauri-apps/api/core";
import type { LanguageSetting, Locale } from "./i18n/locale";

// A repo that brings its own programs isn't touched before the user trusts it
// (trust.rs). When that stops something the user just asked for, ask them and,
// if they agree, do it after all.
const UNTRUSTED = "REPODECK_UNTRUSTED";
export const isUntrusted = (error: string | null | undefined): boolean => !!error?.startsWith(UNTRUSTED);
let askTrust: ((path: string) => Promise<boolean>) | null = null;
export function onTrustNeeded(ask: (path: string) => Promise<boolean>) {
  askTrust = ask;
}

async function invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await call<T>(cmd, args);
  } catch (e) {
    const path = args?.path ?? args?.dir;
    if (e !== `${UNTRUSTED}:act` || typeof path !== "string" || !askTrust) throw e;
    if (await askTrust(path)) return call<T>(cmd, args);
    throw t("errors.notTrusted");
  }
}

export interface Settings {
  roots: string[];
  scanDepth: number;
  pinned: string[];
  lastRepo: string | null;
  graphLimit: number;
  extraRepos: string[];
  groupMode: "folder" | "custom" | "profile";
  customGroups: { id: string; name: string; repos: string[] }[];
  repoOrder: string[];
  groupOrder: string[];
  currentProfile: string | null;
  listScope: "all" | "profile";
  switchGhWithProfile: boolean;
  remoteAvatars: boolean;
  confirmDiscard: boolean;
  aiProvider: string;
  aiModel: string;
  aiExcludes: string[];
  aiOffProfiles: string[];
  uiScale: number;
  experimental: boolean;
  /** The app's language, or the system's. */
  language: LanguageSetting;
}

export interface RemoteRepo {
  fullName: string;
  owner: string;
  name: string;
  cloneUrl: string;
  sshUrl: string;
  private: boolean;
  description: string | null;
  pushedAt: string | null;
}

export interface FileChange {
  path: string;
  orig: string | null;
  index: string;
  worktree: string;
  conflicted: boolean;
  untracked: boolean;
}

export interface BranchInfo {
  head: string | null;
  oid: string | null;
  upstream: string | null;
  ahead: number;
  behind: number;
}

export interface RepoStatus {
  path: string;
  name: string;
  branch: BranchInfo;
  staged: number;
  unstaged: number;
  untracked: number;
  conflicted: number;
  operation: string | null;
  lastCommitTime: number | null;
  files: FileChange[];
  error: string | null;
  /** Absolute path of the config file that set user.email. */
  profile: string | null;
}

/** Changed files; one that is both staged and unstaged counts once. */
export const changeCount = (s: RepoStatus | undefined | null): number => s?.files.length ?? 0;

export interface Commit {
  sha: string;
  parents: string[];
  author: string;
  email: string;
  time: number;
  subject: string;
  refs: string[];
}

export interface Segment {
  from: number;
  to: number;
  color: number;
}

export interface GraphRow {
  commit: Commit;
  col: number;
  color: number;
  up: Segment[];
  down: Segment[];
}

export interface Graph {
  rows: GraphRow[];
  width: number;
  truncated: boolean;
}

export interface Branch {
  name: string;
  remote: boolean;
  sha: string;
  upstream: string | null;
  isHead: boolean;
  track: string;
}

export interface SideCommit {
  sha: string;
  author: string;
  time: number;
  subject: string;
  /** Only an older version of a commit the local branch has. */
  replaced: boolean;
  /** The remote has the same change under another message; a rebase would keep that one. */
  messageLost: boolean;
}

/** The checked-out branch and its remote copy, freshly fetched. */
export interface Divergence {
  branch: string;
  remote: string;
  target: string;
  localSha: string;
  remoteSha: string;
  mine: SideCommit[];
  mineCount: number;
  theirs: SideCommit[];
  theirsCount: number;
  dirty: boolean;
}

export interface ChangedFile {
  status: string;
  path: string;
  orig: string | null;
}

/** A commit that changed one file, and what the file was called there. */
export interface FileCommit {
  sha: string;
  author: string;
  email: string;
  time: number;
  subject: string;
  status: string;
  path: string;
  orig: string | null;
}

export interface FileHistory {
  commits: FileCommit[];
  truncated: boolean;
}

/** Lines next to each other that came with the same commit. */
export interface BlameBlock {
  sha: string;
  author: string;
  email: string;
  time: number;
  subject: string;
  start: number;
  lines: string[];
}

export interface Blame {
  blocks: BlameBlock[];
  binary: boolean;
  truncated: boolean;
}

export interface CommitDetail {
  sha: string;
  parents: string[];
  author: string;
  email: string;
  time: number;
  message: string;
  files: ChangedFile[];
}

export interface Identity {
  name: string | null;
  email: string | null;
  source: string | null;
  pushHost: string | null;
  pushAccount: string | null;
}

export interface Account {
  host: string;
  username: string;
}

export interface Profile {
  id: string;
  displayPath: string;
  label: string;
  userName: string | null;
  userEmail: string | null;
  accounts: Account[];
  folders: string[];
  otherConditions: string[];
  writable: boolean;
  isDefault: boolean;
}

export interface ProfileInput {
  id: string | null;
  label: string;
  userName: string;
  userEmail: string;
  accounts: Account[];
  folders: string[];
}

export interface PullSummary {
  number: number;
  title: string;
  author: string;
  authorAvatar: string;
  head: string;
  headOwner: string;
  headSha: string;
  sameRepo: boolean;
  base: string;
  draft: boolean;
  url: string;
  updatedAt: string;
}

export interface Site {
  kind: "github" | "gitlab" | "bitbucketCloud" | "bitbucketServer" | "azure";
  name: string;
  noun: string;
}

export interface AgentSession {
  tool: "claude" | "codex";
  id: string;
  cwd: string;
  title: string;
  state: "working" | "approval" | "waiting" | "ended";
  updated: number;
  running: boolean;
}

export interface JiraIssue {
  key: string;
  summary: string;
  status: string;
  /** new, indeterminate or done */
  statusCategory: string;
  issueType: string;
  priority: string;
  assignee: string;
  reporter: string;
  updated: string;
  description: string;
  url: string;
}

export interface PullDetail {
  summary: PullSummary;
  body: string;
  state: string;
  merged: boolean;
  mergeable: boolean | null;
  mergeableState: string;
  additions: number;
  deletions: number;
  files: { filename: string; status: string; additions: number; deletions: number }[];
  conversation: { author: string; authorAvatar: string; body: string; at: string; state: string | null }[];
  checks: { name: string; status: string; conclusion: string | null }[];
  mergeMethods: string[];
}

export interface Tag {
  name: string;
  sha: string;
  annotated: boolean;
  time: number;
  message: string;
}

export interface Release {
  tag: string;
  name: string;
  draft: boolean;
  prerelease: boolean;
  publishedAt: string;
  url: string;
  body: string;
  author: string;
  assets: string[];
}

export interface AiStatus {
  claude: string | null;
  codex: string | null;
  anthropicKey: boolean;
  openaiKey: boolean;
  active: string | null;
}
export interface AiSent {
  provider: string;
  files: string[];
  excluded: string[];
  skipped: string[];
  truncated: boolean;
}
export interface AiDraft {
  title: string;
  body: string;
  sent: AiSent;
}
export interface AiFinding {
  severity: string;
  file: string;
  line: number | null;
  title: string;
  detail: string;
}
export interface AiReview {
  findings: AiFinding[];
  sent: AiSent;
}

export interface Stash {
  name: string;
  sha: string;
  time: number;
  message: string;
}
export interface Worktree {
  path: string;
  head: string;
  branch: string | null;
  detached: boolean;
  locked: boolean;
  prunable: boolean;
  main: boolean;
}

export type ProviderId = "github" | "gitlab" | "bitbucket" | "azure" | "jira";

export interface Connection {
  id: string;
  provider: ProviderId;
  host: string;
  username: string;
  method: "oauth" | "token" | "cli";
  orgs: string[];
  clientId: string | null;
  needsReconnect: boolean;
  login: string | null;
  /** The profile this account belongs to (its config file path). */
  profile: string;
  /** Private SSH key used for this account's SSH remotes. */
  sshKey: string | null;
}

export interface SshInfo {
  key: string | null;
  fingerprint: string | null;
  publicKey: string | null;
  terminal: boolean;
}

export interface TrustFindings {
  programs: { name: string; value: string }[];
  hooks: { name: string; value: string }[];
}
export interface Trusted {
  repos: string[];
  folders: string[];
}

export interface DeviceStart {
  deviceCode: string;
  userCode: string;
  verificationUri: string;
  interval: number;
  expiresIn: number;
  clientId: string;
}

/** The names of PollView in accounts/service.rs. */
export type PollResult =
  | { status: "pending" }
  | { status: "slowDown" }
  | { status: "done"; connection: Connection }
  | { status: "denied"; message: string };

export const api = {
  listConnections: () => invoke<Connection[]>("list_connections"),
  cliAccounts: (provider: ProviderId) => invoke<string[]>("cli_accounts", { provider }),
  ghSwitch: (username: string) => invoke<void>("gh_switch", { username }),
  deviceStart: (provider: ProviderId, host: string, clientId: string | null) =>
    invoke<DeviceStart>("device_start", { provider, host, clientId }),
  devicePoll: (provider: ProviderId, host: string, clientId: string, deviceCode: string, custom: boolean, profile: string) =>
    invoke<PollResult>("device_poll", { provider, host, clientId, deviceCode, custom, profile }),
  connectToken: (provider: ProviderId, host: string, token: string, login: string | null, orgs: string[], profile: string) =>
    invoke<Connection>("connect_token", { provider, host, token, login, orgs, profile }),
  connectCli: (provider: ProviderId, profile: string, username: string) =>
    invoke<Connection>("connect_cli", { provider, profile, username }),
  disconnect: (id: string) => invoke<void>("disconnect", { id }),
  aiStatus: () => invoke<AiStatus>("ai_status"),
  aiSetKey: (provider: string, key: string | null) => invoke<void>("ai_set_key", { provider, key }),
  aiTest: () => invoke<string>("ai_test"),
  aiCommitMessage: (path: string) => invoke<AiDraft>("ai_commit_message", { path }),
  aiPrText: (path: string, base: string, head: string) => invoke<AiDraft>("ai_pr_text", { path, base, head }),
  aiReviewStaged: (path: string) => invoke<AiReview>("ai_review_staged", { path }),
  aiReviewPull: (path: string, number: number) => invoke<AiReview>("ai_review_pull", { path, number }),
  accountProfile: (path: string) => invoke<string | null>("account_profile", { path }),
  sshInfo: (id: string) => invoke<SshInfo>("ssh_info", { id }),
  sshUse: (id: string, existing: string | null, title: string, terminal: boolean) =>
    invoke<SshInfo>("ssh_use", { id, existing, title, terminal }),
  sshRemove: (id: string) => invoke<void>("ssh_remove", { id }),
  sshAddToAccount: (id: string, title: string) =>
    invoke<{ added: boolean; message: string; manualUrl: string; publicKey: string }>("ssh_add_to_account", { id, title }),
  stashList: (path: string) => invoke<Stash[]>("stash_list", { path }),
  stashPush: (path: string, message: string, untracked: boolean) => invoke<string>("stash_push", { path, message, untracked }),
  stashApply: (path: string, sha: string, pop: boolean) => invoke<string>("stash_apply", { path, sha, pop }),
  stashDrop: (path: string, sha: string) => invoke<string>("stash_drop", { path, sha }),
  worktreeList: (path: string) => invoke<Worktree[]>("worktree_list", { path }),
  worktreeAdd: (path: string, dir: string, branch: string, newBranch: boolean, base: string) =>
    invoke<string>("worktree_add", { path, dir, branch, newBranch, base }),
  worktreeRemove: (path: string, dir: string, force: boolean) => invoke<string>("worktree_remove", { path, dir, force }),
  discardChanges: (path: string, tracked: string[], untracked: string[]) =>
    invoke<void>("discard_changes", { path, tracked, untracked }),
  revertCommit: (path: string, sha: string) => invoke<string>("revert_commit", { path, sha }),
  rewordCommit: (path: string, sha: string, message: string) => invoke<string>("reword_commit", { path, sha, message }),
  rewordInfo: (path: string, sha: string) =>
    invoke<{ after: number; pushed: boolean; blocked: string | null }>("reword_info", { path, sha }),
  aiMessageForCommit: (path: string, sha: string) => invoke<AiDraft>("ai_message_for_commit", { path, sha }),
  commitPushed: (path: string, sha: string) => invoke<boolean>("commit_pushed", { path, sha }),
  stageFiles: (path: string, files: string[]) => invoke<void>("stage_files", { path, files }),
  /** Which of these files still contain conflict markers. */
  conflictMarkers: (path: string, files: string[]) => invoke<string[]>("conflict_markers", { path, files }),
  unstageFiles: (path: string, files: string[]) => invoke<void>("unstage_files", { path, files }),
  commitChanges: (path: string, message: string, amend: boolean) =>
    invoke<string>("commit_changes", { path, message, amend }),
  lastCommitMessage: (path: string) => invoke<string>("last_commit_message", { path }),
  listTags: (path: string) => invoke<Tag[]>("list_tags", { path }),
  listReleases: (path: string) => invoke<Release[]>("list_releases", { path }),
  jiraMyIssues: (path: string) => invoke<{ connected: boolean; issues: JiraIssue[] }>("jira_my_issues", { path }),
  jiraIssue: (path: string, key: string) => invoke<JiraIssue>("jira_issue", { path, key }),
  agentSessions: (roots: string[]) => invoke<AgentSession[]>("agent_sessions", { roots }),
  agentTools: () => invoke<string[]>("agent_tools"),
  agentStart: (dir: string, tool: "claude" | "codex", resume: string | null = null) => invoke<void>("agent_start", { dir, tool, resume }),
  watchRepo: (path: string) => invoke<void>("watch_repo", { path }),
  commitUrl: (path: string, sha: string) => invoke<string>("commit_url", { path, sha }),
  savePatch: (path: string, sha: string, dest: string) => invoke<void>("save_patch", { path, sha, dest }),
  prSite: (path: string) => invoke<Site>("pr_site", { path }),
  prList: (path: string) => invoke<PullSummary[]>("pr_list", { path }),
  prDetail: (path: string, number: number) => invoke<PullDetail>("pr_detail", { path, number }),
  prCreate: (path: string, base: string, head: string, title: string, body: string, draft: boolean) =>
    invoke<PullSummary>("pr_create", { path, base, head, title, body, draft }),
  /** head: the commit on screen; a pull request that moved on since is not merged. */
  prMerge: (path: string, number: number, method: string, head: string) => invoke<void>("pr_merge", { path, number, method, head }),
  prClose: (path: string, number: number) => invoke<void>("pr_close", { path, number }),
  prComment: (path: string, number: number, body: string) => invoke<void>("pr_comment", { path, number, body }),
  prCheckout: (path: string, number: number, head: string, sameRepo: boolean) =>
    invoke<string>("pr_checkout", { path, number, head, sameRepo }),
  commitAvatars: (path: string) => invoke<Record<string, string>>("commit_avatars", { path }),
  connectionRepos: (id: string) => invoke<RemoteRepo[]>("connection_repos", { id }),
  cloneRepo: (url: string, parent: string, name: string, account: string | null) =>
    invoke<string>("clone_repo", { url, parent, name, account }),
  suggestRepoName: (url: string) => invoke<string | null>("suggest_repo_name", { url }),
  initRepo: (path: string) => invoke<string>("init_repo", { path }),
  findRepoRoot: (path: string) => invoke<string | null>("find_repo_root", { path }),
  githubRepos: () => invoke<{ login: string; repos: RemoteRepo[] }>("github_repos"),
  listProfiles: () => invoke<Profile[]>("list_profiles"),
  saveProfile: (input: ProfileInput) => invoke<Profile>("save_profile", { input }),
  deleteProfile: (id: string) => invoke<void>("delete_profile", { id }),
  /** The macOS menu bar in the app's language (nothing elsewhere). */
  menuLanguage: (language: Locale) => call<void>("menu_language", { language }),
  getSettings: () => invoke<Settings>("get_settings"),
  saveSettings: (settings: Settings) => invoke<Settings>("save_settings", { settings }),
  scanRepos: (roots: string[], depth: number) => invoke<string[]>("scan_repos", { roots, depth }),
  repoStatuses: (paths: string[]) => invoke<RepoStatus[]>("repo_statuses", { paths }),
  repoStatus: (path: string) => invoke<RepoStatus>("repo_status", { path }),
  loadGraph: (path: string, limit: number) => invoke<Graph>("load_graph", { path, limit }),
  divergence: (path: string, push: boolean) => invoke<Divergence>("divergence", { path, push }),
  listBranches: (path: string) => invoke<Branch[]>("list_branches", { path }),
  commitDetail: (path: string, sha: string) => invoke<CommitDetail>("commit_detail", { path, sha }),
  commitFileDiff: (path: string, sha: string, file: string, orig: string | null) =>
    invoke<string>("commit_file_diff", { path, sha, file, orig }),
  fileHistory: (path: string, rev: string, file: string, limit: number) => invoke<FileHistory>("file_history", { path, rev, file, limit }),
  fileBlame: (path: string, rev: string, file: string) => invoke<Blame>("file_blame", { path, rev, file }),
  worktreeFileDiff: (path: string, file: string, orig: string | null, untracked: boolean) =>
    invoke<string>("worktree_file_diff", { path, file, orig, untracked }),
  action: (path: string, action: string, args: string[] = []) =>
    invoke<string>("git_action", { path, action, args }),
  /** Fetch without asking anything: for many repos at once. */
  fetchQuietly: (path: string) => call<string>("git_action", { path, action: "fetch", args: [] }),
  trustFindings: (path: string) => call<TrustFindings>("trust_findings", { path }),
  trustList: () => call<Trusted>("trust_list"),
  trustAdd: (path: string, folder: boolean) => call<Trusted>("trust_add", { path, folder }),
  trustRemove: (path: string) => call<Trusted>("trust_remove", { path }),
  identity: (path: string) => invoke<Identity>("repo_identity", { path }),
  pullRequestUrl: (path: string, base: string, head: string) =>
    invoke<string>("pull_request_url", { path, base, head }),
  openIn: (app: "vscode" | "terminal" | "finder", path: string) => invoke<void>("open_in", { app, path }),
};

/** What went wrong, for the screen. To find out which error it is, look at the error itself: this is translated. */
export function errorText(e: unknown): string {
  if (typeof e === "string" && isUntrusted(e)) return t("errors.untrusted");
  if (typeof e === "string") return backendText(e);
  if (e instanceof Error) return e.message;
  return JSON.stringify(e);
}

export function relativeTime(epochSeconds: number | null): string {
  if (!epochSeconds) return "";
  const diff = Date.now() / 1000 - epochSeconds;
  if (diff < 60) return t("time.now");
  if (diff < 3600) return t("time.minutes", { n: Math.floor(diff / 60) });
  if (diff < 86400) return t("time.hours", { n: Math.floor(diff / 3600) });
  if (diff < 86400 * 30) return t("time.days", { n: Math.floor(diff / 86400) });
  if (diff < 86400 * 365) return t("time.months", { n: Math.floor(diff / (86400 * 30)) });
  return t("time.years", { n: Math.floor(diff / (86400 * 365)) });
}

export function formatDate(epochSeconds: number): string {
  const d = new Date(epochSeconds * 1000);
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}`;
}
