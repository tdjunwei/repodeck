//! Pull requests (merge requests on GitLab) for a repo, asked with the account
//! of the repo's own profile. One module per host; this one picks the host,
//! holds the shared shapes and the git side (checkout, branch names).

mod azure;
mod bitbucket;
mod github;
mod gitlab;

use crate::accounts::store::Provider;
use crate::git::{self, GitError, GitResult};
use serde::Serialize;
use serde_json::Value;

pub use github::{merge_methods, parse_checks, parse_conversation, parse_files, parse_pulls};

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PullSummary {
    pub number: u64,
    pub title: String,
    pub author: String,
    pub author_avatar: String,
    pub head: String,
    pub head_owner: String,
    pub head_sha: String,
    /// The head branch lives in this repo (not a fork).
    pub same_repo: bool,
    pub base: String,
    pub draft: bool,
    pub url: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PullFile {
    pub filename: String,
    pub status: String,
    pub additions: u64,
    pub deletions: u64,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PullComment {
    pub author: String,
    pub author_avatar: String,
    pub body: String,
    pub at: String,
    /// Reviews: APPROVED, CHANGES_REQUESTED, COMMENTED, DISMISSED. None for comments.
    pub state: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Check {
    pub name: String,
    /// queued, in_progress or completed (GitHub's words, for every host)
    pub status: String,
    /// success, failure, cancelled, skipped, neutral; None while running
    pub conclusion: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PullDetail {
    pub summary: PullSummary,
    pub body: String,
    pub state: String,
    pub merged: bool,
    pub mergeable: Option<bool>,
    pub mergeable_state: String,
    pub additions: u64,
    pub deletions: u64,
    pub files: Vec<PullFile>,
    pub conversation: Vec<PullComment>,
    pub checks: Vec<Check>,
    pub merge_methods: Vec<String>,
}

/// Which API a repo's pull requests live behind.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Github,
    Gitlab,
    BitbucketCloud,
    BitbucketServer,
    Azure,
}

/// What the UI calls the host and its pull requests.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Site {
    pub kind: Kind,
    /// "GitHub", "GitLab", "Bitbucket", "Azure DevOps"
    pub name: String,
    /// "pull request" or "merge request"
    pub noun: String,
}

impl Kind {
    pub fn of(provider: Provider, host: &str) -> Kind {
        match provider {
            Provider::Github => Kind::Github,
            Provider::Gitlab => Kind::Gitlab,
            Provider::Bitbucket if host.eq_ignore_ascii_case("bitbucket.org") => Kind::BitbucketCloud,
            Provider::Bitbucket => Kind::BitbucketServer,
            Provider::Azure => Kind::Azure,
            // never chosen for a repo (helper::pick leaves Jira out)
            Provider::Jira => Kind::Github,
        }
    }
    /// A guess from the host name alone, for labels before any account is connected.
    pub fn guess(host: &str) -> Kind {
        let h = host.to_lowercase();
        if h.contains("gitlab") {
            Kind::Gitlab
        } else if h == "bitbucket.org" {
            Kind::BitbucketCloud
        } else if h.contains("bitbucket") {
            Kind::BitbucketServer
        } else if h == "dev.azure.com" {
            Kind::Azure
        } else {
            Kind::Github
        }
    }
    pub fn site(self) -> Site {
        let (name, noun) = match self {
            Kind::Github => ("GitHub", "pull request"),
            Kind::Gitlab => ("GitLab", "merge request"),
            Kind::BitbucketCloud | Kind::BitbucketServer => ("Bitbucket", "pull request"),
            Kind::Azure => ("Azure DevOps", "pull request"),
        };
        Site { kind: self, name: name.into(), noun: noun.into() }
    }
}

/// A remote as the account store sees it: Azure's SSH and old visualstudio.com
/// remotes become dev.azure.com/<org>/<project>/_git/<repo>.
pub fn normalize_remote(host: &str, path: &str) -> (String, String) {
    let host = host.to_lowercase();
    let path = path.trim_matches('/').trim_end_matches(".git").to_string();
    if host == "ssh.dev.azure.com" || host == "vs-ssh.visualstudio.com" {
        let p: Vec<&str> = path.split('/').collect();
        if p.len() == 4 && p[0] == "v3" {
            return ("dev.azure.com".into(), format!("{}/{}/_git/{}", p[1], p[2], p[3]));
        }
    }
    if let Some(org) = host.strip_suffix(".visualstudio.com") {
        let p = path.strip_prefix("DefaultCollection/").unwrap_or(&path);
        return ("dev.azure.com".into(), format!("{org}/{p}"));
    }
    (host, path)
}

/// A remote's path that stays what it looks like inside a URL: no way up or
/// out ("..", "%2e", "?", "#") to some other part of the host's API.
pub(crate) fn plain_path(path: &str) -> bool {
    let p = path.to_lowercase();
    !p.contains(['?', '#', '\\', '\0'])
        && !p.chars().any(char::is_control)
        && !["%2e", "%2f", "%5c", "%3f", "%23", "%00", "%25"].iter().any(|e| p.contains(e))
        && !p.split('/').any(|s| s == ".." || s == ".")
}

/// The repo's API root on its host, from the connection's host and the remote path.
pub fn api_root(kind: Kind, host: &str, path: &str) -> Option<String> {
    if !plain_path(path) {
        return None;
    }
    let parts: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    match kind {
        Kind::Github => (parts.len() == 2).then(|| format!("{}/repos/{}", crate::accounts::providers::github_api(host), path)),
        Kind::Gitlab => (parts.len() >= 2).then(|| format!("https://{host}/api/v4/projects/{}", encode_all(path))),
        Kind::BitbucketCloud => (parts.len() == 2).then(|| format!("https://api.bitbucket.org/2.0/repositories/{path}")),
        Kind::BitbucketServer => {
            // https: [context/]scm/<project>/<repo>; ssh: <project>/<repo>
            let (context, rest): (Vec<&str>, Vec<&str>) = match parts.iter().position(|p| *p == "scm") {
                Some(i) => (parts[..i].to_vec(), parts[i + 1..].to_vec()),
                None => (vec![], parts.clone()),
            };
            if rest.len() != 2 {
                return None;
            }
            let ctx = if context.is_empty() { String::new() } else { format!("/{}", context.join("/")) };
            Some(format!("https://{host}{ctx}/rest/api/1.0/projects/{}/repos/{}", rest[0], rest[1]))
        }
        Kind::Azure => match parts.as_slice() {
            [org, project, "_git", repo] => Some(format!("https://dev.azure.com/{org}/{project}/_apis/git/repositories/{repo}")),
            // a repo named like its project may leave the project out
            [org, "_git", repo] => Some(format!("https://dev.azure.com/{org}/{repo}/_apis/git/repositories/{repo}")),
            _ => None,
        },
    }
}

/// api_root, but a Bitbucket Data Center connection's own root URL wins over
/// what the remote says (port, http, context path).
pub fn api_root_for(kind: Kind, host: &str, root: Option<&str>, path: &str) -> Option<String> {
    match (kind, root) {
        (Kind::BitbucketServer, Some(root)) if plain_path(path) => {
            let parts: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
            let rest = match parts.iter().position(|p| *p == "scm") {
                Some(i) => &parts[i + 1..],
                None => &parts[..],
            };
            (rest.len() == 2).then(|| format!("{}/rest/api/1.0/projects/{}/repos/{}", root.trim_end_matches('/'), rest[0], rest[1]))
        }
        _ => api_root(kind, host, path),
    }
}

/// The page of a commit on the repo's host. `root` is a Bitbucket Data
/// Center connection's root URL, when there is one.
pub fn commit_web_url(kind: Kind, host: &str, path: &str, root: Option<&str>, sha: &str) -> Option<String> {
    let parts: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    match kind {
        Kind::Github => (parts.len() == 2).then(|| format!("https://{host}/{path}/commit/{sha}")),
        Kind::Gitlab => (parts.len() >= 2).then(|| format!("https://{host}/{path}/-/commit/{sha}")),
        Kind::BitbucketCloud => (parts.len() == 2).then(|| format!("https://bitbucket.org/{path}/commits/{sha}")),
        Kind::BitbucketServer => {
            let api = api_root_for(kind, host, root, path)?;
            let (base, rest) = api.split_once("/rest/api/1.0/")?;
            Some(format!("{base}/{rest}/commits/{sha}"))
        }
        Kind::Azure => match parts.as_slice() {
            [org, project, "_git", repo] => Some(format!("https://dev.azure.com/{org}/{project}/_git/{repo}/commit/{sha}")),
            [org, "_git", repo] => Some(format!("https://dev.azure.com/{org}/_git/{repo}/commit/{sha}")),
            _ => None,
        },
    }
}

/// The commit's page on origin's host.
pub fn commit_url(repo: &str, sha: &str) -> GitResult<String> {
    let (kind, host, path, root) = crate::accounts::service::origin_info(repo)
        .ok_or_else(|| GitError::Failed("This repo has no origin RepoDeck understands.".into()))?;
    commit_web_url(kind, &host, &path, root.as_deref(), sha).ok_or_else(|| GitError::Failed(format!("RepoDeck doesn't know the web address of {host}/{path}.")))
}

/// Percent-encode everything but unreserved characters ("/" too).
pub fn encode_all(s: &str) -> String {
    s.bytes()
        .map(|x| if x.is_ascii_alphanumeric() || b"-._~".contains(&x) { (x as char).to_string() } else { format!("%{x:02X}") })
        .collect()
}

/// Unix milliseconds -> "2026-12-15T08:30:00Z".
pub fn iso_from_ms(ms: i64) -> String {
    let secs = ms.div_euclid(1000);
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // civil-from-days (Howard Hinnant)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", rem / 3600, rem % 3600 / 60, rem % 60)
}

pub(crate) fn st(v: &Value, ptr: &str) -> String {
    v.pointer(ptr).and_then(Value::as_str).unwrap_or_default().to_string()
}
pub(crate) fn num(v: &Value, ptr: &str) -> u64 {
    v.pointer(ptr).and_then(Value::as_u64).unwrap_or(0)
}

/// Added and removed lines of a unified diff body.
pub(crate) fn count_lines(diff: &str) -> (u64, u64) {
    diff.lines().fold((0, 0), |(a, d), l| {
        if l.starts_with('+') && !l.starts_with("+++") {
            (a + 1, d)
        } else if l.starts_with('-') && !l.starts_with("---") {
            (a, d + 1)
        } else {
            (a, d)
        }
    })
}

/// One row per check name (the UI keys rows by name); the first one wins.
pub(crate) fn dedup_checks(list: Vec<Check>) -> Vec<Check> {
    let mut seen = std::collections::HashSet::new();
    list.into_iter().filter(|c| seen.insert(c.name.clone())).collect()
}

/// How to reach one repo's API.
pub struct Ctx {
    pub kind: Kind,
    pub auth: String,
    /// The repo's API root (see api_root).
    pub api: String,
    /// The remote path, e.g. "owner/name" or "org/project/_git/repo".
    pub slug: String,
    /// The connection's host.
    pub host: String,
}

fn ctx(repo: &str) -> GitResult<Ctx> {
    crate::accounts::service::forge_for_repo(repo)
}

/// What the UI calls this repo's host and its pull requests. Never fails: a
/// repo without a connected account gets a guess from its remote.
pub fn site(repo: &str) -> Site {
    crate::accounts::service::forge_kind(repo).site()
}

pub fn list(repo: &str) -> GitResult<Vec<PullSummary>> {
    let c = ctx(repo)?;
    match c.kind {
        Kind::Github => github::list(&c),
        Kind::Gitlab => gitlab::list(&c),
        Kind::BitbucketCloud => bitbucket::cloud_list(&c),
        Kind::BitbucketServer => bitbucket::server_list(&c),
        Kind::Azure => azure::list(&c),
    }
}

pub fn detail(repo: &str, number: u64) -> GitResult<PullDetail> {
    let c = ctx(repo)?;
    match c.kind {
        Kind::Github => github::detail(&c, number),
        Kind::Gitlab => gitlab::detail(&c, number),
        Kind::BitbucketCloud => bitbucket::cloud_detail(&c, number),
        Kind::BitbucketServer => bitbucket::server_detail(&c, number),
        Kind::Azure => azure::detail(&c, number),
    }
}

/// The pull request's changes as a unified diff (for AI review).
pub fn diff(repo: &str, number: u64) -> GitResult<String> {
    let c = ctx(repo)?;
    match c.kind {
        Kind::Github => github::diff(&c, number),
        Kind::Gitlab => gitlab::diff(&c, number),
        Kind::BitbucketCloud => bitbucket::cloud_diff(&c, number),
        Kind::BitbucketServer => bitbucket::server_diff(&c, number),
        Kind::Azure => azure::diff(&c, repo, number),
    }
}

/// Create a pull request; a head branch without upstream is pushed first.
pub fn create(repo: &str, base: &str, head: &str, title: &str, body: &str, draft: bool) -> GitResult<PullSummary> {
    let (base, head) = (branch_name(base), branch_name(head));
    if title.trim().is_empty() {
        return Err(GitError::Failed("A pull request needs a title.".into()));
    }
    git::check_name(head)?;
    let c = ctx(repo)?;
    if !git::succeeds(repo, &["rev-parse", "--verify", "--quiet", &format!("refs/remotes/origin/{head}")]) {
        git::run_network(repo, "origin", &["push", "-u", "origin", head])?;
    }
    let title = title.trim();
    match c.kind {
        Kind::Github => github::create(&c, base, head, title, body, draft),
        Kind::Gitlab => gitlab::create(&c, base, head, title, body, draft),
        Kind::BitbucketCloud => bitbucket::cloud_create(&c, base, head, title, body, draft),
        Kind::BitbucketServer => bitbucket::server_create(&c, base, head, title, body, draft),
        Kind::Azure => azure::create(&c, base, head, title, body, draft),
    }
}

/// Merge the pull request at commit `seen`, the one the user was looking at.
pub fn merge(repo: &str, number: u64, method: &str, seen: &str) -> GitResult<()> {
    let c = ctx(repo)?;
    match c.kind {
        Kind::Github => github::merge(&c, number, method, seen),
        Kind::Gitlab => gitlab::merge(&c, number, method, seen),
        // no way to name the commit in the request: look right before it
        Kind::BitbucketCloud => {
            still_at(&bitbucket::cloud_head(&c, number)?, seen)?;
            bitbucket::cloud_merge(&c, number, method)
        }
        Kind::BitbucketServer => bitbucket::server_merge(&c, number, seen),
        Kind::Azure => azure::merge(&c, number, method, seen),
    }
}

pub(crate) const MOVED: &str = "New commits were pushed to this pull request after you opened it. Nothing was merged; reopen it and look at them first.";

/// The pull request's head is still the commit the user saw (either may be shortened).
pub(crate) fn still_at(now: &str, seen: &str) -> GitResult<()> {
    let same = seen.len() >= 7 && now.len() >= 7 && (now.starts_with(seen) || seen.starts_with(now));
    if same { Ok(()) } else { Err(GitError::Failed(MOVED.into())) }
}

pub fn close(repo: &str, number: u64) -> GitResult<()> {
    let c = ctx(repo)?;
    match c.kind {
        Kind::Github => github::close(&c, number),
        Kind::Gitlab => gitlab::close(&c, number),
        Kind::BitbucketCloud => bitbucket::cloud_close(&c, number),
        Kind::BitbucketServer => bitbucket::server_close(&c, number),
        Kind::Azure => azure::close(&c, number),
    }
}

pub fn comment(repo: &str, number: u64, body: &str) -> GitResult<()> {
    if body.trim().is_empty() {
        return Err(GitError::Failed("Write something first.".into()));
    }
    let c = ctx(repo)?;
    match c.kind {
        Kind::Github => github::comment(&c, number, body),
        Kind::Gitlab => gitlab::comment(&c, number, body),
        Kind::BitbucketCloud => bitbucket::cloud_comment(&c, number, body),
        Kind::BitbucketServer => bitbucket::server_comment(&c, number, body),
        Kind::Azure => azure::comment(&c, number, body),
    }
}

/// The ref a host keeps for a pull request's head, for checking out forks.
pub fn pull_ref(kind: Kind, number: u64) -> Option<String> {
    match kind {
        Kind::Github => Some(format!("pull/{number}/head")),
        Kind::Gitlab => Some(format!("merge-requests/{number}/head")),
        Kind::BitbucketServer => Some(format!("pull-requests/{number}/from")),
        // Bitbucket Cloud keeps none; Azure only keeps the merge result
        Kind::BitbucketCloud | Kind::Azure => None,
    }
}

/// "origin/feat/x" (a remote branch from the graph) -> "feat/x".
pub fn branch_name(b: &str) -> &str {
    b.strip_prefix("origin/").unwrap_or(b)
}

/// Check out a PR at its latest version: its own branch when it lives in this
/// repo, else local branch pr/<n> from the host's pull ref.
pub fn checkout(repo: &str, number: u64, head: &str, same_repo: bool) -> GitResult<String> {
    let kind = crate::accounts::service::forge_kind(repo);
    checkout_from(repo, number, head, same_repo, pull_ref(kind, number).as_deref())
}

fn checkout_from(repo: &str, number: u64, head: &str, same_repo: bool, pull_ref: Option<&str>) -> GitResult<String> {
    git::check_name(head)?;
    // where the PR is kept between checkouts, to tell its commits from the user's
    let (local, source, kept) = if same_repo {
        (head.to_string(), format!("refs/heads/{head}"), format!("refs/remotes/origin/{head}"))
    } else {
        let r = pull_ref.ok_or_else(|| GitError::Failed("This host keeps no branch for pull requests from forks, so RepoDeck can't check this one out.".into()))?;
        (format!("pr/{number}"), format!("refs/{r}"), format!("refs/repodeck/pull/{number}"))
    };
    let rev = |r: &str| git::run(repo, &["rev-parse", "--verify", "--quiet", r]).ok().map(|s| s.trim().to_string());
    let before = rev(&kept);
    git::run_network(repo, "origin", &["fetch", "origin", &format!("+{source}:{kept}")])?;
    if rev(&format!("refs/heads/{local}")).is_none() {
        let track = if same_repo { "--track" } else { "--no-track" };
        crate::repo::switch(repo, &["-c", &local, track, &kept], &local)?;
        return Ok(local);
    }
    crate::repo::switch(repo, &[&local], &local)?;
    let (mine, new) = (rev("HEAD"), rev(&kept));
    let contains = |a: &str, b: &str| git::succeeds(repo, &["merge-base", "--is-ancestor", b, a]);
    if contains("HEAD", &kept) {
        // up to date, maybe with commits of the user's on top
    } else if contains(&kept, "HEAD") {
        git::run_verbose(repo, &["merge", "--ff-only", &kept])?;
    } else if mine.is_some() && mine == before && new.is_some() {
        // the PR was rewritten and nothing was added here; --keep refuses to lose unsaved changes
        git::run_verbose(repo, &["reset", "--keep", &kept])?;
    } else {
        return Err(GitError::Failed(format!(
            "Checked out {local}, but it is not the pull request's latest version: it has commits the pull request doesn't. Merge or delete {local}, then check out again."
        )));
    }
    Ok(local)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checking_out_a_pull_request_again_brings_its_latest_version() {
        let base = crate::profiles::testutil::home();
        let g = |d: &str, a: &[&str]| {
            let o = std::process::Command::new("git").arg("-C").arg(base.join(d)).args(["-c", "user.name=T", "-c", "user.email=t@x", "-c", "commit.gpgsign=false"]).args(a).output().unwrap();
            assert!(o.status.success(), "git {a:?}: {}", String::from_utf8_lossy(&o.stderr));
            String::from_utf8_lossy(&o.stdout).trim().to_string()
        };
        std::fs::create_dir_all(base.join("author")).unwrap();
        g("author", &["init", "-q", "-b", "main"]);
        g("author", &["commit", "-q", "--allow-empty", "-m", "base"]);
        g(".", &["clone", "-q", "--bare", "author", "hub.git"]);
        g(".", &["clone", "-q", "hub.git", "me"]);
        g("author", &["remote", "add", "origin", "../hub.git"]);
        let me = base.join("me").to_string_lossy().to_string();
        let push = |msg: &str, amend: bool| {
            let mut c = vec!["commit", "-q", "--allow-empty", "-m", msg];
            if amend {
                c.push("--amend");
            }
            g("author", &c);
            g("author", &["push", "-qf", "origin", "HEAD:refs/pull/7/head", "HEAD:refs/heads/feat/x"]);
        };
        let top = || g("me", &["log", "-1", "--format=%s"]);
        for (same, local) in [(false, "pr/7"), (true, "feat/x")] {
            let co = || checkout_from(&me, 7, "feat/x", same, Some("pull/7/head"));
            push("v1", false);
            assert_eq!(co().unwrap(), local);
            assert_eq!(top(), "v1");
            g("me", &["switch", "-q", "main"]);
            push("v2", false);
            co().unwrap();
            assert_eq!(top(), "v2", "new commits arrive");
            push("v2 rewritten", true);
            co().unwrap();
            assert_eq!(top(), "v2 rewritten", "a force push too");
            g("me", &["commit", "-q", "--allow-empty", "-m", "mine"]);
            co().unwrap();
            assert_eq!(top(), "mine", "own commits on top stay");
            push("v3", true);
            assert!(co().unwrap_err().to_string().contains("not the pull request's latest"));
            assert_eq!(top(), "mine", "own commits are never thrown away");
        }
        assert!(checkout_from(&me, 3, "x", false, None).is_err(), "no ref to fetch: say so");
        assert!(checkout_from(&me, 3, "--upload-pack=x", true, None).is_err(), "a name is never an option");
        assert_eq!(pull_ref(Kind::Gitlab, 3).unwrap(), "merge-requests/3/head");
        assert!(pull_ref(Kind::BitbucketCloud, 3).is_none());
        let graph = crate::graph::load(&me, 50).unwrap();
        assert!(graph.rows.iter().all(|r| r.commit.refs.iter().all(|x| !x.contains("repodeck"))));
    }

    #[test]
    fn a_pull_request_that_moved_is_not_merged() {
        assert!(still_at("abcdef1234567890", "abcdef1234567890").is_ok());
        assert!(still_at("abcdef123456", "abcdef1234567890").is_ok(), "Bitbucket Cloud shortens");
        assert!(still_at("fffffff234567890", "abcdef1234567890").is_err());
        assert!(still_at("abcdef1234567890", "").is_err(), "nothing seen, nothing merged");
    }

    #[test]
    fn branch_names_from_the_drag_lose_the_remote() {
        assert_eq!(branch_name("origin/feat/x"), "feat/x");
        assert_eq!(branch_name("feat/x"), "feat/x");
    }

    #[test]
    fn azure_remotes_of_every_shape_become_one_path() {
        let want = ("dev.azure.com".to_string(), "contoso/Shop/_git/web".to_string());
        assert_eq!(normalize_remote("dev.azure.com", "contoso/Shop/_git/web"), want);
        assert_eq!(normalize_remote("ssh.dev.azure.com", "v3/contoso/Shop/web"), want);
        assert_eq!(normalize_remote("contoso.visualstudio.com", "Shop/_git/web"), want);
        assert_eq!(normalize_remote("contoso.visualstudio.com", "DefaultCollection/Shop/_git/web"), want);
        assert_eq!(normalize_remote("GitHub.com", "o/r.git"), ("github.com".into(), "o/r".into()));
    }

    #[test]
    fn api_roots_per_host() {
        assert_eq!(api_root(Kind::Github, "github.com", "o/r").unwrap(), "https://api.github.com/repos/o/r");
        assert_eq!(api_root(Kind::Github, "ghe.corp", "o/r").unwrap(), "https://ghe.corp/api/v3/repos/o/r");
        assert_eq!(api_root(Kind::Gitlab, "gitlab.com", "grp/sub/app").unwrap(), "https://gitlab.com/api/v4/projects/grp%2Fsub%2Fapp");
        assert_eq!(api_root(Kind::BitbucketCloud, "bitbucket.org", "team/app").unwrap(), "https://api.bitbucket.org/2.0/repositories/team/app");
        assert_eq!(api_root(Kind::BitbucketServer, "git.corp", "scm/PROJ/app").unwrap(), "https://git.corp/rest/api/1.0/projects/PROJ/repos/app");
        assert_eq!(api_root(Kind::BitbucketServer, "git.corp", "bitbucket/scm/PROJ/app").unwrap(), "https://git.corp/bitbucket/rest/api/1.0/projects/PROJ/repos/app");
        assert_eq!(api_root(Kind::BitbucketServer, "git.corp", "proj/app").unwrap(), "https://git.corp/rest/api/1.0/projects/proj/repos/app", "ssh remote");
        assert_eq!(api_root(Kind::Azure, "dev.azure.com", "contoso/Shop/_git/web").unwrap(), "https://dev.azure.com/contoso/Shop/_apis/git/repositories/web");
        assert!(api_root(Kind::Github, "github.com", "just-one").is_none());
        assert!(api_root(Kind::Azure, "dev.azure.com", "contoso/web").is_none());
        assert_eq!(api_root(Kind::Azure, "dev.azure.com", "contoso/_git/Shop").unwrap(), "https://dev.azure.com/contoso/Shop/_apis/git/repositories/Shop");
        assert_eq!(
            api_root_for(Kind::BitbucketServer, "git.corp", Some("http://git.corp:7990/bb"), "proj/app").unwrap(),
            "http://git.corp:7990/bb/rest/api/1.0/projects/proj/repos/app",
            "the connection's root wins: ssh remotes carry no port or context"
        );
    }

    #[test]
    fn commit_pages_per_host() {
        let sha = "abc123";
        assert_eq!(commit_web_url(Kind::Github, "github.com", "o/r", None, sha).unwrap(), "https://github.com/o/r/commit/abc123");
        assert_eq!(commit_web_url(Kind::Gitlab, "gitlab.com", "g/sub/app", None, sha).unwrap(), "https://gitlab.com/g/sub/app/-/commit/abc123");
        assert_eq!(commit_web_url(Kind::BitbucketCloud, "bitbucket.org", "t/app", None, sha).unwrap(), "https://bitbucket.org/t/app/commits/abc123");
        assert_eq!(
            commit_web_url(Kind::BitbucketServer, "git.corp", "scm/PROJ/app", Some("https://git.corp:8443/bb"), sha).unwrap(),
            "https://git.corp:8443/bb/projects/PROJ/repos/app/commits/abc123"
        );
        assert_eq!(commit_web_url(Kind::Azure, "dev.azure.com", "c/Shop/_git/web", None, sha).unwrap(), "https://dev.azure.com/c/Shop/_git/web/commit/abc123");
    }

    #[test]
    fn kinds_and_names() {
        assert_eq!(Kind::of(Provider::Bitbucket, "bitbucket.org"), Kind::BitbucketCloud);
        assert_eq!(Kind::of(Provider::Bitbucket, "git.corp"), Kind::BitbucketServer);
        assert_eq!(Kind::guess("gitlab.corp.dev"), Kind::Gitlab);
        assert_eq!(Kind::Gitlab.site().noun, "merge request");
        assert_eq!(Kind::Azure.site().name, "Azure DevOps");
    }

    #[test]
    fn times_and_line_counts() {
        assert_eq!(iso_from_ms(0), "1970-01-01T00:00:00Z");
        assert_eq!(iso_from_ms(1_797_323_400_000), "2026-12-15T08:30:00Z");
        assert_eq!(count_lines("@@ -1,2 +1,2 @@\n-a\n+b\n+c\n ctx\n--- x\n"), (2, 1));
    }
}
