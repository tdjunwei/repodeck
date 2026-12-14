//! GitHub pull requests for a repo, asked with the account of the repo's own
//! profile (see accounts::service::github_for_repo).

use crate::accounts::providers::{get_json, ok, send_json};
use crate::git::{self, GitError, GitResult};
use serde::Serialize;
use serde_json::{json, Value};

const API: &str = "https://api.github.com";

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
    pub status: String,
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

fn st(v: &Value, ptr: &str) -> String {
    v.pointer(ptr).and_then(Value::as_str).unwrap_or_default().to_string()
}
fn num(v: &Value, ptr: &str) -> u64 {
    v.pointer(ptr).and_then(Value::as_u64).unwrap_or(0)
}

fn summary(p: &Value, slug: &str) -> Option<PullSummary> {
    let head_repo = st(p, "/head/repo/full_name");
    Some(PullSummary {
        number: p.get("number")?.as_u64()?,
        title: st(p, "/title"),
        author: st(p, "/user/login"),
        author_avatar: st(p, "/user/avatar_url"),
        head: st(p, "/head/ref"),
        head_owner: st(p, "/head/repo/owner/login"),
        head_sha: st(p, "/head/sha"),
        same_repo: !head_repo.is_empty() && head_repo.eq_ignore_ascii_case(slug),
        base: st(p, "/base/ref"),
        draft: p.get("draft").and_then(Value::as_bool).unwrap_or(false),
        url: st(p, "/html_url"),
        updated_at: st(p, "/updated_at"),
    })
}

pub fn parse_pulls(v: &Value, slug: &str) -> Vec<PullSummary> {
    v.as_array().into_iter().flatten().filter_map(|p| summary(p, slug)).collect()
}

pub fn parse_files(v: &Value) -> Vec<PullFile> {
    v.as_array()
        .into_iter()
        .flatten()
        .map(|f| PullFile {
            filename: st(f, "/filename"),
            status: st(f, "/status"),
            additions: num(f, "/additions"),
            deletions: num(f, "/deletions"),
        })
        .collect()
}

/// Comments and submitted reviews, oldest first. Pending reviews are drafts
/// only their author sees, so they are left out.
pub fn parse_conversation(comments: &Value, reviews: &Value) -> Vec<PullComment> {
    let mut out: Vec<PullComment> = comments
        .as_array()
        .into_iter()
        .flatten()
        .map(|c| PullComment {
            author: st(c, "/user/login"),
            author_avatar: st(c, "/user/avatar_url"),
            body: st(c, "/body"),
            at: st(c, "/created_at"),
            state: None,
        })
        .collect();
    for r in reviews.as_array().into_iter().flatten() {
        let state = st(r, "/state");
        if state == "PENDING" || state.is_empty() {
            continue;
        }
        out.push(PullComment {
            author: st(r, "/user/login"),
            author_avatar: st(r, "/user/avatar_url"),
            body: st(r, "/body"),
            at: st(r, "/submitted_at"),
            state: Some(state),
        });
    }
    out.sort_by(|a, b| a.at.cmp(&b.at));
    out
}

pub fn parse_checks(v: &Value) -> Vec<Check> {
    v.pointer("/check_runs")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|c| Check {
            name: st(c, "/name"),
            status: st(c, "/status"),
            conclusion: c.get("conclusion").and_then(Value::as_str).map(str::to_string),
        })
        .collect()
}

/// The merge methods the repo allows; all three when GitHub doesn't say.
pub fn merge_methods(repo: &Value) -> Vec<String> {
    [("allow_merge_commit", "merge"), ("allow_squash_merge", "squash"), ("allow_rebase_merge", "rebase")]
        .iter()
        .filter(|(k, _)| repo.get(*k).and_then(Value::as_bool).unwrap_or(true))
        .map(|(_, m)| m.to_string())
        .collect()
}

/// The git commands that check out a PR: its branch when it lives in this
/// repo, else GitHub's pull/<n>/head ref as local branch pr/<n>.
pub fn checkout_commands(same_repo: bool, head: &str, number: u64, local_exists: bool) -> Vec<Vec<String>> {
    let v = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    if same_repo {
        let switch = if local_exists {
            v(&["switch", head])
        } else {
            v(&["switch", "-c", head, "--track", &format!("origin/{head}")])
        };
        vec![v(&["fetch", "origin", head]), switch]
    } else {
        let local = format!("pr/{number}");
        if local_exists {
            vec![v(&["switch", &local])]
        } else {
            vec![v(&["fetch", "origin", &format!("pull/{number}/head:{local}")]), v(&["switch", &local])]
        }
    }
}

/// "origin/feat/x" (a remote branch from the graph) -> "feat/x".
pub fn branch_name(b: &str) -> &str {
    b.strip_prefix("origin/").unwrap_or(b)
}

fn gh(repo: &str) -> GitResult<(String, String)> {
    crate::accounts::service::github_for_repo(repo)
}

pub fn list(repo: &str) -> GitResult<Vec<PullSummary>> {
    let (auth, slug) = gh(repo)?;
    let (s, v) = get_json(&format!("{API}/repos/{slug}/pulls?state=open&per_page=100"), &auth)?;
    Ok(parse_pulls(&ok(s, v, "Listing pull requests")?, &slug))
}

pub fn detail(repo: &str, number: u64) -> GitResult<PullDetail> {
    let (auth, slug) = gh(repo)?;
    let base = format!("{API}/repos/{slug}");
    let (s, p) = get_json(&format!("{base}/pulls/{number}"), &auth)?;
    let p = ok(s, p, "Reading the pull request")?;
    let summary = summary(&p, &slug).ok_or_else(|| GitError::Failed("Unexpected answer from GitHub.".into()))?;
    let get = |url: String| -> Value { get_json(&url, &auth).ok().filter(|(s, _)| (200..300).contains(s)).map(|(_, v)| v).unwrap_or(Value::Null) };
    // the rest at once: files, comments, reviews, checks, repo settings
    let urls = [
        format!("{base}/pulls/{number}/files?per_page=100"),
        format!("{base}/issues/{number}/comments?per_page=100"),
        format!("{base}/pulls/{number}/reviews?per_page=100"),
        format!("{base}/commits/{}/check-runs?per_page=100", summary.head_sha),
        base.clone(),
    ];
    let got: Vec<Value> = std::thread::scope(|sc| {
        let handles: Vec<_> = urls.iter().map(|u| sc.spawn(|| get(u.clone()))).collect();
        handles.into_iter().map(|h| h.join().unwrap_or(Value::Null)).collect()
    });
    let files = parse_files(&got[0]);
    let conversation = parse_conversation(&got[1], &got[2]);
    let checks = parse_checks(&got[3]);
    let merge_methods = merge_methods(&got[4]);
    Ok(PullDetail {
        body: st(&p, "/body"),
        state: st(&p, "/state"),
        merged: p.get("merged").and_then(Value::as_bool).unwrap_or(false),
        mergeable: p.get("mergeable").and_then(Value::as_bool),
        mergeable_state: st(&p, "/mergeable_state"),
        additions: num(&p, "/additions"),
        deletions: num(&p, "/deletions"),
        summary,
        files,
        conversation,
        checks,
        merge_methods,
    })
}

/// Create a PR; a head branch without upstream is pushed first.
pub fn create(repo: &str, base: &str, head: &str, title: &str, body: &str, draft: bool) -> GitResult<PullSummary> {
    let (base, head) = (branch_name(base), branch_name(head));
    if title.trim().is_empty() {
        return Err(GitError::Failed("A pull request needs a title.".into()));
    }
    let (auth, slug) = gh(repo)?;
    if !git::succeeds(repo, &["rev-parse", "--verify", "--quiet", &format!("refs/remotes/origin/{head}")]) {
        git::run_network(repo, "origin", &["push", "-u", "origin", head])?;
    }
    let body = json!({ "title": title.trim(), "head": head, "base": base, "body": body, "draft": draft });
    let (s, v) = send_json("POST", &format!("{API}/repos/{slug}/pulls"), &auth, &body)?;
    let v = ok(s, v, "Creating the pull request")?;
    summary(&v, &slug).ok_or_else(|| GitError::Failed("Unexpected answer from GitHub.".into()))
}

pub fn merge(repo: &str, number: u64, method: &str) -> GitResult<()> {
    let (auth, slug) = gh(repo)?;
    let (s, v) = send_json("PUT", &format!("{API}/repos/{slug}/pulls/{number}/merge"), &auth, &json!({ "merge_method": method }))?;
    ok(s, v, "Merging").map(|_| ())
}

pub fn close(repo: &str, number: u64) -> GitResult<()> {
    let (auth, slug) = gh(repo)?;
    let (s, v) = send_json("PATCH", &format!("{API}/repos/{slug}/pulls/{number}"), &auth, &json!({ "state": "closed" }))?;
    ok(s, v, "Closing").map(|_| ())
}

pub fn comment(repo: &str, number: u64, body: &str) -> GitResult<()> {
    if body.trim().is_empty() {
        return Err(GitError::Failed("Write something first.".into()));
    }
    let (auth, slug) = gh(repo)?;
    let (s, v) = send_json("POST", &format!("{API}/repos/{slug}/issues/{number}/comments"), &auth, &json!({ "body": body }))?;
    ok(s, v, "Commenting").map(|_| ())
}

pub fn checkout(repo: &str, number: u64, head: &str, same_repo: bool) -> GitResult<String> {
    let local = if same_repo { head.to_string() } else { format!("pr/{number}") };
    let exists = git::succeeds(repo, &["rev-parse", "--verify", "--quiet", &format!("refs/heads/{local}")]);
    for cmd in checkout_commands(same_repo, head, number, exists) {
        let args: Vec<&str> = cmd.iter().map(String::as_str).collect();
        if args[0] == "fetch" {
            git::run_network(repo, "origin", &args)?;
        } else {
            git::run_verbose(repo, &args)?;
        }
    }
    Ok(local)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn pr(n: u64, head_repo: &str) -> serde_json::Value {
        json!({
            "number": n, "title": "Add login", "draft": n == 2, "html_url": format!("https://github.com/o/r/pull/{n}"),
            "updated_at": "2026-12-14T10:00:00Z",
            "user": {"login": "alice", "avatar_url": "https://avatars.githubusercontent.com/u/1?v=4"},
            "head": {"ref": "feat/login", "sha": "abc123", "repo": {"full_name": head_repo, "owner": {"login": head_repo.split('/').next().unwrap()}}},
            "base": {"ref": "main", "repo": {"full_name": "o/r"}}
        })
    }

    #[test]
    fn lists_pull_requests_and_tells_forks_apart() {
        let list = parse_pulls(&json!([pr(1, "o/r"), pr(2, "fork/r")]), "o/r");
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].number, 1);
        assert_eq!(list[0].head, "feat/login");
        assert_eq!(list[0].base, "main");
        assert_eq!(list[0].author, "alice");
        assert!(list[0].same_repo && !list[0].draft);
        assert!(!list[1].same_repo && list[1].draft);
        assert_eq!(list[1].head_owner, "fork");
    }

    #[test]
    fn a_deleted_fork_counts_as_another_repo() {
        let mut p = pr(3, "o/r");
        p["head"]["repo"] = serde_json::Value::Null;
        assert!(!parse_pulls(&json!([p]), "o/r")[0].same_repo);
    }

    #[test]
    fn comments_and_reviews_merge_in_time_order() {
        let comments = json!([{"user": {"login": "bob", "avatar_url": "a"}, "body": "looks good", "created_at": "2026-12-14T12:00:00Z"}]);
        let reviews = json!([
            {"user": {"login": "carol", "avatar_url": "b"}, "body": "", "state": "APPROVED", "submitted_at": "2026-12-14T11:00:00Z"},
            {"user": {"login": "dan", "avatar_url": "c"}, "body": "", "state": "PENDING", "submitted_at": null}
        ]);
        let all = parse_conversation(&comments, &reviews);
        assert_eq!(all.len(), 2, "pending reviews are private drafts");
        assert_eq!(all[0].author, "carol");
        assert_eq!(all[0].state.as_deref(), Some("APPROVED"));
        assert_eq!(all[1].body, "looks good");
    }

    #[test]
    fn checks_and_files_and_merge_methods() {
        let runs = json!({"check_runs": [{"name": "test (macos)", "status": "completed", "conclusion": "success"}, {"name": "lint", "status": "in_progress", "conclusion": null}]});
        let checks = parse_checks(&runs);
        assert_eq!(checks.len(), 2);
        assert_eq!(checks[1].conclusion, None);

        let files = parse_files(&json!([{"filename": "src/a.rs", "status": "modified", "additions": 3, "deletions": 1}]));
        assert_eq!((files[0].filename.as_str(), files[0].additions, files[0].deletions), ("src/a.rs", 3, 1));

        assert_eq!(merge_methods(&json!({"allow_merge_commit": true, "allow_squash_merge": false, "allow_rebase_merge": true})), vec!["merge", "rebase"]);
        assert_eq!(merge_methods(&json!({})), vec!["merge", "squash", "rebase"], "unknown: offer all, GitHub refuses what it must");
    }

    #[test]
    fn checkout_fetches_the_branch_or_the_pull_ref() {
        let s = |v: Vec<Vec<String>>| v.iter().map(|c| c.join(" ")).collect::<Vec<_>>();
        assert_eq!(s(checkout_commands(true, "feat/login", 7, false)), vec!["fetch origin feat/login", "switch -c feat/login --track origin/feat/login"]);
        assert_eq!(s(checkout_commands(true, "feat/login", 7, true)), vec!["fetch origin feat/login", "switch feat/login"]);
        assert_eq!(s(checkout_commands(false, "main", 7, false)), vec!["fetch origin pull/7/head:pr/7", "switch pr/7"]);
        assert_eq!(s(checkout_commands(false, "main", 7, true)), vec!["switch pr/7"], "existing pr branch is not overwritten");
    }

    #[test]
    fn branch_names_from_the_drag_lose_the_remote() {
        assert_eq!(branch_name("origin/feat/x"), "feat/x");
        assert_eq!(branch_name("feat/x"), "feat/x");
    }
}
