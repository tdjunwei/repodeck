//! GitHub (github.com and Enterprise Server) pull requests.

use super::{num, st, Check, Ctx, PullComment, PullDetail, PullFile, PullSummary};
use crate::accounts::providers::{get_json, get_text, ok, send_json};
use crate::git::{GitError, GitResult};
use serde_json::{json, Value};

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

fn bad() -> GitError {
    GitError::Failed("Unexpected answer from GitHub.".into())
}

pub fn list(c: &Ctx) -> GitResult<Vec<PullSummary>> {
    let (s, v) = get_json(&format!("{}/pulls?state=open&per_page=100", c.api), &c.auth)?;
    Ok(parse_pulls(&ok(s, v, "Listing pull requests")?, &c.slug))
}

pub fn detail(c: &Ctx, number: u64) -> GitResult<PullDetail> {
    let (auth, base) = (&c.auth, &c.api);
    let (s, p) = get_json(&format!("{base}/pulls/{number}"), auth)?;
    let p = ok(s, p, "Reading the pull request")?;
    let summary = summary(&p, &c.slug).ok_or_else(bad)?;
    let get = |url: String| -> Value { get_json(&url, auth).ok().filter(|(s, _)| (200..300).contains(s)).map(|(_, v)| v).unwrap_or(Value::Null) };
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
    Ok(PullDetail {
        body: st(&p, "/body"),
        state: st(&p, "/state"),
        merged: p.get("merged").and_then(Value::as_bool).unwrap_or(false),
        mergeable: p.get("mergeable").and_then(Value::as_bool),
        mergeable_state: st(&p, "/mergeable_state"),
        additions: num(&p, "/additions"),
        deletions: num(&p, "/deletions"),
        summary,
        files: parse_files(&got[0]),
        conversation: parse_conversation(&got[1], &got[2]),
        checks: parse_checks(&got[3]),
        merge_methods: merge_methods(&got[4]),
    })
}

pub fn diff(c: &Ctx, number: u64) -> GitResult<String> {
    let (code, diff) = get_text(&format!("{}/pulls/{number}", c.api), &c.auth, "application/vnd.github.diff")?;
    if !(200..300).contains(&code) {
        return Err(GitError::Failed(format!("GitHub answered {code} for the pull request's diff.")));
    }
    Ok(diff)
}

pub fn create(c: &Ctx, base: &str, head: &str, title: &str, body: &str, draft: bool) -> GitResult<PullSummary> {
    let req = json!({ "title": title, "head": head, "base": base, "body": body, "draft": draft });
    let (s, v) = send_json("POST", &format!("{}/pulls", c.api), &c.auth, &req)?;
    summary(&ok(s, v, "Creating the pull request")?, &c.slug).ok_or_else(bad)
}

pub fn merge(c: &Ctx, number: u64, method: &str, seen: &str) -> GitResult<()> {
    super::still_at(seen, seen)?; // an empty sha would merge whatever is there
    let (s, v) = send_json("PUT", &format!("{}/pulls/{number}/merge", c.api), &c.auth, &json!({ "merge_method": method, "sha": seen }))?;
    if s == 409 {
        return Err(GitError::Failed(super::MOVED.into()));
    }
    ok(s, v, "Merging").map(|_| ())
}

pub fn close(c: &Ctx, number: u64) -> GitResult<()> {
    let (s, v) = send_json("PATCH", &format!("{}/pulls/{number}", c.api), &c.auth, &json!({ "state": "closed" }))?;
    ok(s, v, "Closing").map(|_| ())
}

pub fn comment(c: &Ctx, number: u64, body: &str) -> GitResult<()> {
    let (s, v) = send_json("POST", &format!("{}/issues/{number}/comments", c.api), &c.auth, &json!({ "body": body }))?;
    ok(s, v, "Commenting").map(|_| ())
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

}
