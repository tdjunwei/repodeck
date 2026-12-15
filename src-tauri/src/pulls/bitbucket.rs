//! Bitbucket pull requests: Cloud (API 2.0) and Data Center / Server (REST 1.0).

use super::{dedup_checks, iso_from_ms, num, st, Check, Ctx, PullComment, PullDetail, PullFile, PullSummary};
use crate::accounts::providers::{get_json, get_text, ok, send_json};
use crate::git::{GitError, GitResult};
use serde_json::{json, Value};

fn bad() -> GitError {
    GitError::Failed("Unexpected answer from Bitbucket.".into())
}

fn get_ok(c: &Ctx, url: &str) -> Value {
    get_json(url, &c.auth).ok().filter(|(s, _)| (200..300).contains(s)).map(|(_, v)| v).unwrap_or(Value::Null)
}

fn values(v: &Value) -> impl Iterator<Item = &Value> {
    v.get("values").and_then(Value::as_array).into_iter().flatten()
}

fn text(c: &Ctx, url: &str, what: &str) -> GitResult<String> {
    let (code, t) = get_text(url, &c.auth, "text/plain")?;
    if !(200..300).contains(&code) {
        return Err(GitError::Failed(format!("Bitbucket answered {code} for {what}.")));
    }
    Ok(t)
}

/// Build states in GitHub's words.
fn build_check(name: String, state: &str) -> Check {
    let (status, conclusion) = match state {
        "SUCCESSFUL" => ("completed", Some("success")),
        "FAILED" => ("completed", Some("failure")),
        "STOPPED" | "CANCELLED" => ("completed", Some("cancelled")),
        _ => ("in_progress", None),
    };
    Check { name, status: status.into(), conclusion: conclusion.map(str::to_string) }
}

// ---------------------------------------------------------------- Cloud

pub fn cloud_summary(p: &Value) -> Option<PullSummary> {
    let from = st(p, "/source/repository/full_name");
    let to = st(p, "/destination/repository/full_name");
    Some(PullSummary {
        number: p.get("id")?.as_u64()?,
        title: st(p, "/title"),
        author: { let n = st(p, "/author/nickname"); if n.is_empty() { st(p, "/author/display_name") } else { n } },
        author_avatar: st(p, "/author/links/avatar/href"),
        head: st(p, "/source/branch/name"),
        head_owner: from.split('/').next().unwrap_or_default().to_string(),
        head_sha: st(p, "/source/commit/hash"),
        same_repo: !from.is_empty() && from.eq_ignore_ascii_case(&to),
        base: st(p, "/destination/branch/name"),
        draft: p.get("draft").and_then(Value::as_bool).unwrap_or(false),
        url: st(p, "/links/html/href"),
        updated_at: st(p, "/updated_on"),
    })
}

pub fn cloud_files(v: &Value) -> Vec<PullFile> {
    values(v)
        .map(|f| {
            let path = { let n = st(f, "/new/path"); if n.is_empty() { st(f, "/old/path") } else { n } };
            PullFile { filename: path, status: st(f, "/status"), additions: num(f, "/lines_added"), deletions: num(f, "/lines_removed") }
        })
        .collect()
}

/// Comments plus each participant's approval or change request.
pub fn cloud_conversation(pr: &Value, comments: &Value) -> Vec<PullComment> {
    let mut out: Vec<PullComment> = values(comments)
        .filter(|c| !c.get("deleted").and_then(Value::as_bool).unwrap_or(false))
        .map(|c| PullComment {
            author: st(c, "/user/nickname"),
            author_avatar: st(c, "/user/links/avatar/href"),
            body: st(c, "/content/raw"),
            at: st(c, "/created_on"),
            state: None,
        })
        .collect();
    for p in pr.get("participants").and_then(Value::as_array).into_iter().flatten() {
        let state = match st(p, "/state").as_str() {
            "approved" => "APPROVED",
            "changes_requested" => "CHANGES_REQUESTED",
            _ => continue,
        };
        out.push(PullComment {
            author: st(p, "/user/nickname"),
            author_avatar: st(p, "/user/links/avatar/href"),
            body: String::new(),
            at: st(p, "/participated_on"),
            state: Some(state.into()),
        });
    }
    out.sort_by(|a, b| a.at.cmp(&b.at));
    out
}

pub fn cloud_checks(v: &Value) -> Vec<Check> {
    dedup_checks(values(v).map(|s| build_check({ let n = st(s, "/name"); if n.is_empty() { st(s, "/key") } else { n } }, &st(s, "/state"))).collect())
}

/// RepoDeck's method names -> Bitbucket Cloud's merge strategies.
pub fn cloud_strategy(method: &str) -> &'static str {
    match method {
        "squash" => "squash",
        "fast_forward" => "fast_forward",
        _ => "merge_commit",
    }
}

pub fn cloud_list(c: &Ctx) -> GitResult<Vec<PullSummary>> {
    let (s, v) = get_json(&format!("{}/pullrequests?state=OPEN&pagelen=50", c.api), &c.auth)?;
    Ok(values(&ok(s, v, "Listing pull requests")?).filter_map(cloud_summary).collect())
}

pub fn cloud_detail(c: &Ctx, number: u64) -> GitResult<PullDetail> {
    let base = format!("{}/pullrequests/{number}", c.api);
    let (s, p) = get_json(&base, &c.auth)?;
    let p = ok(s, p, "Reading the pull request")?;
    let summary = cloud_summary(&p).ok_or_else(bad)?;
    let (files, comments, statuses) = std::thread::scope(|sc| {
        let f = sc.spawn(|| get_ok(c, &format!("{base}/diffstat?pagelen=100")));
        let m = sc.spawn(|| get_ok(c, &format!("{base}/comments?pagelen=100")));
        let k = sc.spawn(|| get_ok(c, &format!("{base}/statuses?pagelen=100")));
        (f.join().unwrap_or(Value::Null), m.join().unwrap_or(Value::Null), k.join().unwrap_or(Value::Null))
    });
    let files = cloud_files(&files);
    let state = st(&p, "/state");
    Ok(PullDetail {
        body: st(&p, "/description"),
        state: if state == "OPEN" { "open".into() } else { "closed".into() },
        merged: state == "MERGED",
        // Cloud only says at merge time
        mergeable: None,
        mergeable_state: String::new(),
        additions: files.iter().map(|f| f.additions).sum(),
        deletions: files.iter().map(|f| f.deletions).sum(),
        summary,
        files,
        conversation: cloud_conversation(&p, &comments),
        checks: cloud_checks(&statuses),
        merge_methods: vec!["merge".into(), "squash".into(), "fast_forward".into()],
    })
}

pub fn cloud_diff(c: &Ctx, number: u64) -> GitResult<String> {
    text(c, &format!("{}/pullrequests/{number}/diff", c.api), "the pull request's diff")
}

pub fn cloud_create(c: &Ctx, base: &str, head: &str, title: &str, body: &str, draft: bool) -> GitResult<PullSummary> {
    let req = json!({
        "title": title, "description": body, "draft": draft,
        "source": { "branch": { "name": head } }, "destination": { "branch": { "name": base } }
    });
    let (s, v) = send_json("POST", &format!("{}/pullrequests", c.api), &c.auth, &req)?;
    cloud_summary(&ok(s, v, "Creating the pull request")?).ok_or_else(bad)
}

pub fn cloud_head(c: &Ctx, number: u64) -> GitResult<String> {
    let (s, p) = get_json(&format!("{}/pullrequests/{number}", c.api), &c.auth)?;
    Ok(st(&ok(s, p, "Reading the pull request")?, "/source/commit/hash"))
}

pub fn cloud_merge(c: &Ctx, number: u64, method: &str) -> GitResult<()> {
    let req = json!({ "merge_strategy": cloud_strategy(method) });
    let (s, v) = send_json("POST", &format!("{}/pullrequests/{number}/merge", c.api), &c.auth, &req)?;
    ok(s, v, "Merging").map(|_| ())
}

pub fn cloud_close(c: &Ctx, number: u64) -> GitResult<()> {
    let (s, v) = send_json("POST", &format!("{}/pullrequests/{number}/decline", c.api), &c.auth, &json!({}))?;
    ok(s, v, "Declining").map(|_| ())
}

pub fn cloud_comment(c: &Ctx, number: u64, body: &str) -> GitResult<()> {
    let req = json!({ "content": { "raw": body } });
    let (s, v) = send_json("POST", &format!("{}/pullrequests/{number}/comments", c.api), &c.auth, &req)?;
    ok(s, v, "Commenting").map(|_| ())
}

// ---------------------------------------------------------------- Data Center / Server

fn repo_id(r: &Value) -> String {
    format!("{}/{}", st(r, "/project/key"), st(r, "/slug")).to_lowercase()
}

pub fn server_summary(p: &Value) -> Option<PullSummary> {
    let from = p.pointer("/fromRef/repository").cloned().unwrap_or(Value::Null);
    let to = p.pointer("/toRef/repository").cloned().unwrap_or(Value::Null);
    let updated = p.get("updatedDate").and_then(Value::as_i64).map(iso_from_ms).unwrap_or_default();
    Some(PullSummary {
        number: p.get("id")?.as_u64()?,
        title: st(p, "/title"),
        author: st(p, "/author/user/name"),
        author_avatar: String::new(),
        head: st(p, "/fromRef/displayId"),
        head_owner: st(&from, "/project/key"),
        head_sha: st(p, "/fromRef/latestCommit"),
        same_repo: !from.is_null() && repo_id(&from) == repo_id(&to),
        base: st(p, "/toRef/displayId"),
        draft: p.get("draft").and_then(Value::as_bool).unwrap_or(false),
        url: p.pointer("/links/self/0/href").and_then(Value::as_str).unwrap_or_default().to_string(),
        updated_at: updated,
    })
}

pub fn server_files(v: &Value) -> Vec<PullFile> {
    values(v)
        .map(|f| {
            let status = match st(f, "/type").as_str() {
                "ADD" | "COPY" => "added",
                "DELETE" => "removed",
                "MOVE" => "renamed",
                _ => "modified",
            };
            // the change list carries no line counts
            PullFile { filename: st(f, "/path/toString"), status: status.into(), additions: 0, deletions: 0 }
        })
        .collect()
}

/// Comments, approvals and "needs work" from the activity stream (newest first there).
pub fn server_conversation(v: &Value) -> Vec<PullComment> {
    let mut out: Vec<PullComment> = values(v)
        .filter_map(|a| {
            let at = a.get("createdDate").and_then(Value::as_i64).map(iso_from_ms).unwrap_or_default();
            let (body, state) = match st(a, "/action").as_str() {
                "COMMENTED" if st(a, "/commentAction") == "ADDED" => (st(a, "/comment/text"), None),
                "APPROVED" => (String::new(), Some("APPROVED".to_string())),
                "REVIEWED" => (String::new(), Some("CHANGES_REQUESTED".to_string())),
                _ => return None,
            };
            Some(PullComment { author: st(a, "/user/name"), author_avatar: String::new(), body, at, state })
        })
        .collect();
    out.sort_by(|a, b| a.at.cmp(&b.at));
    out
}

/// (mergeable, why not) from the merge check.
pub fn server_mergeable(v: &Value) -> (Option<bool>, String) {
    let Some(can) = v.get("canMerge").and_then(Value::as_bool) else { return (None, String::new()) };
    if v.get("conflicted").and_then(Value::as_bool).unwrap_or(false) {
        return (Some(false), "conflicts".into());
    }
    let vetoes: Vec<String> = v.get("vetoes").and_then(Value::as_array).into_iter().flatten().map(|x| st(x, "/summaryMessage")).filter(|s| !s.is_empty()).collect();
    (Some(can), vetoes.join("; "))
}

pub fn server_checks(v: &Value) -> Vec<Check> {
    dedup_checks(values(v).map(|s| build_check({ let n = st(s, "/name"); if n.is_empty() { st(s, "/key") } else { n } }, &st(s, "/state"))).collect())
}

/// "https://host[/ctx]" and (project key, repo slug) from the repo's API root.
pub fn server_parts(api: &str) -> Option<(String, String, String)> {
    let (root, rest) = api.split_once("/rest/api/1.0/projects/")?;
    let (key, slug) = rest.split_once("/repos/")?;
    Some((root.to_string(), key.to_string(), slug.trim_end_matches('/').to_string()))
}

fn server_version(c: &Ctx, number: u64) -> GitResult<i64> {
    let (s, p) = get_json(&format!("{}/pull-requests/{number}", c.api), &c.auth)?;
    ok(s, p, "Reading the pull request")?.get("version").and_then(Value::as_i64).ok_or_else(bad)
}

pub fn server_list(c: &Ctx) -> GitResult<Vec<PullSummary>> {
    let (s, v) = get_json(&format!("{}/pull-requests?state=OPEN&limit=100", c.api), &c.auth)?;
    Ok(values(&ok(s, v, "Listing pull requests")?).filter_map(server_summary).collect())
}

pub fn server_detail(c: &Ctx, number: u64) -> GitResult<PullDetail> {
    let base = format!("{}/pull-requests/{number}", c.api);
    let (s, p) = get_json(&base, &c.auth)?;
    let p = ok(s, p, "Reading the pull request")?;
    let summary = server_summary(&p).ok_or_else(bad)?;
    let root = server_parts(&c.api).map(|x| x.0).unwrap_or_default();
    let sha = summary.head_sha.clone();
    let (changes, activity, check, builds) = std::thread::scope(|sc| {
        let f = sc.spawn(|| get_ok(c, &format!("{base}/changes?limit=1000")));
        let a = sc.spawn(|| get_ok(c, &format!("{base}/activities?limit=100")));
        let m = sc.spawn(|| get_ok(c, &format!("{base}/merge")));
        let b = sc.spawn(|| get_ok(c, &format!("{root}/rest/build-status/1.0/commits/{sha}")));
        (f.join().unwrap_or(Value::Null), a.join().unwrap_or(Value::Null), m.join().unwrap_or(Value::Null), b.join().unwrap_or(Value::Null))
    });
    let state = st(&p, "/state");
    let (mergeable, mergeable_state) = server_mergeable(&check);
    Ok(PullDetail {
        body: st(&p, "/description"),
        state: if state == "OPEN" { "open".into() } else { "closed".into() },
        merged: state == "MERGED",
        mergeable,
        mergeable_state,
        additions: 0,
        deletions: 0,
        summary,
        files: server_files(&changes),
        conversation: server_conversation(&activity),
        checks: server_checks(&builds),
        // the server applies the repo's default strategy
        merge_methods: vec!["merge".into()],
    })
}

pub fn server_diff(c: &Ctx, number: u64) -> GitResult<String> {
    text(c, &format!("{}/pull-requests/{number}.diff", c.api), "the pull request's diff")
}

pub fn server_create(c: &Ctx, base: &str, head: &str, title: &str, body: &str, draft: bool) -> GitResult<PullSummary> {
    let (_, key, slug) = server_parts(&c.api).ok_or_else(bad)?;
    let r = |b: &str| json!({ "id": format!("refs/heads/{b}"), "repository": { "slug": slug, "project": { "key": key } } });
    let mut req = json!({ "title": title, "description": body, "fromRef": r(head), "toRef": r(base) });
    if draft {
        // drafts exist from Data Center 8.18; older servers refuse the field
        req["draft"] = json!(true);
    }
    let (s, v) = send_json("POST", &format!("{}/pull-requests", c.api), &c.auth, &req)?;
    server_summary(&ok(s, v, "Creating the pull request")?).ok_or_else(bad)
}

pub fn server_merge(c: &Ctx, number: u64, seen: &str) -> GitResult<()> {
    // the version changes with every push, so what is checked here is what gets merged
    let (s, p) = get_json(&format!("{}/pull-requests/{number}", c.api), &c.auth)?;
    let p = ok(s, p, "Reading the pull request")?;
    super::still_at(&st(&p, "/fromRef/latestCommit"), seen)?;
    let v = p.get("version").and_then(Value::as_i64).ok_or_else(bad)?;
    let (s, r) = send_json("POST", &format!("{}/pull-requests/{number}/merge?version={v}", c.api), &c.auth, &json!({}))?;
    server_ok(s, r, "Merging")
}

pub fn server_close(c: &Ctx, number: u64) -> GitResult<()> {
    let v = server_version(c, number)?;
    let (s, r) = send_json("POST", &format!("{}/pull-requests/{number}/decline?version={v}", c.api), &c.auth, &json!({}))?;
    server_ok(s, r, "Declining")
}

pub fn server_comment(c: &Ctx, number: u64, body: &str) -> GitResult<()> {
    let (s, r) = send_json("POST", &format!("{}/pull-requests/{number}/comments", c.api), &c.auth, &json!({ "text": body }))?;
    server_ok(s, r, "Commenting")
}

/// The server puts its reasons in errors[].message.
fn server_ok(status: u16, v: Value, what: &str) -> GitResult<()> {
    if !(200..300).contains(&status) {
        let msg: Vec<String> = v.get("errors").and_then(Value::as_array).into_iter().flatten().map(|e| st(e, "/message")).filter(|m| !m.is_empty()).collect();
        if !msg.is_empty() {
            return Err(GitError::Failed(format!("{what}: {}", msg.join("; "))));
        }
    }
    ok(status, v, what).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cloud_pull_requests() {
        let p = json!({
            "id": 4, "title": "Add login", "draft": false, "state": "OPEN", "updated_on": "2026-12-14T10:00:00Z",
            "author": {"nickname": "alice", "links": {"avatar": {"href": "https://bb/a.png"}}},
            "source": {"branch": {"name": "feat/login"}, "commit": {"hash": "abc123"}, "repository": {"full_name": "team/app"}},
            "destination": {"branch": {"name": "main"}, "repository": {"full_name": "team/app"}},
            "links": {"html": {"href": "https://bitbucket.org/team/app/pull-requests/4"}},
            "participants": [{"user": {"nickname": "carol"}, "state": "approved", "participated_on": "2026-12-14T11:00:00Z"}, {"user": {"nickname": "dan"}, "state": null}]
        });
        let s = cloud_summary(&p).unwrap();
        assert_eq!((s.number, s.head.as_str(), s.base.as_str(), s.author.as_str()), (4, "feat/login", "main", "alice"));
        assert!(s.same_repo);
        let comments = json!({"values": [{"content": {"raw": "nice"}, "user": {"nickname": "bob"}, "created_on": "2026-12-14T12:00:00Z"}, {"deleted": true, "content": {"raw": "x"}}]});
        let conv = cloud_conversation(&p, &comments);
        assert_eq!(conv.len(), 2);
        assert_eq!(conv[0].state.as_deref(), Some("APPROVED"));
        assert_eq!(conv[1].body, "nice");
        let files = cloud_files(&json!({"values": [{"status": "removed", "lines_added": 0, "lines_removed": 4, "old": {"path": "gone.rs"}, "new": null}]}));
        assert_eq!((files[0].filename.as_str(), files[0].deletions), ("gone.rs", 4));
        let checks = cloud_checks(&json!({"values": [{"name": "build", "state": "SUCCESSFUL"}, {"key": "lint", "state": "INPROGRESS"}]}));
        assert_eq!((checks[0].conclusion.as_deref(), checks[1].name.as_str(), checks[1].conclusion.as_deref()), (Some("success"), "lint", None));
        assert_eq!(cloud_strategy("merge"), "merge_commit");
    }

    #[test]
    fn server_pull_requests() {
        let repo = json!({"slug": "app", "project": {"key": "PROJ"}});
        let fork = json!({"slug": "app", "project": {"key": "~ALICE"}});
        let p = |from: &Value| json!({
            "id": 7, "title": "Fix", "updatedDate": 1_797_323_400_000_i64, "draft": true,
            "author": {"user": {"name": "alice"}},
            "fromRef": {"displayId": "fix/x", "latestCommit": "def456", "repository": from},
            "toRef": {"displayId": "main", "repository": repo},
            "links": {"self": [{"href": "https://git.corp/projects/PROJ/repos/app/pull-requests/7"}]}
        });
        let s = server_summary(&p(&repo)).unwrap();
        assert_eq!((s.number, s.head.as_str(), s.updated_at.as_str()), (7, "fix/x", "2026-12-15T08:30:00Z"));
        assert!(s.same_repo && s.draft);
        assert!(!server_summary(&p(&fork)).unwrap().same_repo);
        let act = json!({"values": [
            {"action": "COMMENTED", "commentAction": "ADDED", "createdDate": 2000, "user": {"name": "bob"}, "comment": {"text": "why?"}},
            {"action": "COMMENTED", "commentAction": "EDITED", "createdDate": 3000, "user": {"name": "bob"}, "comment": {"text": "why?!"}},
            {"action": "REVIEWED", "createdDate": 1000, "user": {"name": "carol"}},
            {"action": "OPENED", "createdDate": 500, "user": {"name": "alice"}}
        ]});
        let conv = server_conversation(&act);
        assert_eq!(conv.len(), 2, "edits and opening are not conversation");
        assert_eq!(conv[0].state.as_deref(), Some("CHANGES_REQUESTED"));
        assert_eq!(conv[1].body, "why?");
        assert_eq!(server_mergeable(&json!({"canMerge": false, "conflicted": false, "vetoes": [{"summaryMessage": "Needs 2 approvals"}]})), (Some(false), "Needs 2 approvals".into()));
        assert_eq!(server_mergeable(&json!({"canMerge": false, "conflicted": true})).1, "conflicts");
        assert_eq!(server_mergeable(&Value::Null).0, None);
        let f = server_files(&json!({"values": [{"path": {"toString": "src/a.java"}, "type": "MOVE"}]}));
        assert_eq!((f[0].filename.as_str(), f[0].status.as_str()), ("src/a.java", "renamed"));
        assert_eq!(
            server_parts("https://git.corp/bb/rest/api/1.0/projects/PROJ/repos/app"),
            Some(("https://git.corp/bb".into(), "PROJ".into(), "app".into()))
        );
    }
}
