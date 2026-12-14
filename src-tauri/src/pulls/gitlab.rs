//! GitLab merge requests (gitlab.com and self-managed), REST API v4.

use super::{count_lines, dedup_checks, st, Check, Ctx, PullComment, PullDetail, PullFile, PullSummary};
use crate::accounts::providers::{get_json, ok, send_json};
use crate::git::{GitError, GitResult};
use serde_json::{json, Value};

/// Self-managed servers answer with "/uploads/..." pictures.
fn picture(host: &str, url: String) -> String {
    if url.starts_with('/') {
        format!("https://{host}{url}")
    } else {
        url
    }
}

pub fn summary(m: &Value, host: &str) -> Option<PullSummary> {
    let same = m.get("source_project_id").and_then(Value::as_u64) == m.get("target_project_id").and_then(Value::as_u64);
    Some(PullSummary {
        number: m.get("iid")?.as_u64()?,
        title: st(m, "/title"),
        author: st(m, "/author/username"),
        author_avatar: picture(host, st(m, "/author/avatar_url")),
        head: st(m, "/source_branch"),
        head_owner: st(m, "/author/username"),
        head_sha: st(m, "/sha"),
        same_repo: same,
        base: st(m, "/target_branch"),
        draft: m.get("draft").or_else(|| m.get("work_in_progress")).and_then(Value::as_bool).unwrap_or(false),
        url: st(m, "/web_url"),
        updated_at: st(m, "/updated_at"),
    })
}

pub fn parse_list(v: &Value, host: &str) -> Vec<PullSummary> {
    v.as_array().into_iter().flatten().filter_map(|m| summary(m, host)).collect()
}

/// (state, merged) in GitHub's words.
pub fn state(m: &Value) -> (String, bool) {
    match st(m, "/state").as_str() {
        "merged" => ("closed".into(), true),
        "closed" => ("closed".into(), false),
        _ => ("open".into(), false),
    }
}

/// Whether GitLab would merge now: None while it is still checking.
pub fn mergeable(m: &Value) -> (Option<bool>, String) {
    let s = st(m, "/detailed_merge_status");
    let s = if s.is_empty() { st(m, "/merge_status") } else { s };
    let v = match s.as_str() {
        "mergeable" | "can_be_merged" => Some(true),
        "" | "checking" | "unchecked" | "preparing" | "approvals_syncing" | "cannot_be_merged_recheck" => None,
        _ => Some(false),
    };
    (v, s.replace('_', " "))
}

/// Files with their line counts, from /diffs (an array) or the older /changes.
pub fn parse_diffs(v: &Value) -> Vec<(PullFile, String)> {
    let list = v.as_array().or_else(|| v.get("changes").and_then(Value::as_array));
    list.into_iter()
        .flatten()
        .map(|d| {
            let body = st(d, "/diff");
            let (additions, deletions) = count_lines(&body);
            let flag = |k: &str| d.get(k).and_then(Value::as_bool).unwrap_or(false);
            let status = if flag("new_file") {
                "added"
            } else if flag("deleted_file") {
                "removed"
            } else if flag("renamed_file") {
                "renamed"
            } else {
                "modified"
            };
            let file = PullFile { filename: st(d, "/new_path"), status: status.into(), additions, deletions };
            let (old, new) = (st(d, "/old_path"), st(d, "/new_path"));
            let from = if status == "added" { "/dev/null".to_string() } else { format!("a/{old}") };
            let to = if status == "removed" { "/dev/null".to_string() } else { format!("b/{new}") };
            let text = format!("diff --git a/{old} b/{new}\n--- {from}\n+++ {to}\n{body}");
            (file, text)
        })
        .collect()
}

/// Comments, plus approvals and change requests (GitLab keeps those as system notes).
pub fn parse_notes(v: &Value, host: &str) -> Vec<PullComment> {
    let mut out: Vec<PullComment> = v
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|n| {
            let body = st(n, "/body");
            let system = n.get("system").and_then(Value::as_bool).unwrap_or(false);
            let state = if !system {
                None
            } else if body.starts_with("approved this merge request") {
                Some("APPROVED".to_string())
            } else if body.starts_with("requested changes") {
                Some("CHANGES_REQUESTED".to_string())
            } else {
                return None;
            };
            Some(PullComment {
                author: st(n, "/author/username"),
                author_avatar: picture(host, st(n, "/author/avatar_url")),
                body: if state.is_some() { String::new() } else { body },
                at: st(n, "/created_at"),
                state,
            })
        })
        .collect();
    out.sort_by(|a, b| a.at.cmp(&b.at));
    out
}

pub fn parse_jobs(v: &Value) -> Vec<Check> {
    let list = v
        .as_array()
        .into_iter()
        .flatten()
        .map(|j| {
            let allowed = j.get("allow_failure").and_then(Value::as_bool).unwrap_or(false);
            let (status, conclusion) = match st(j, "/status").as_str() {
                "success" => ("completed", Some("success")),
                "failed" if allowed => ("completed", Some("neutral")),
                "failed" => ("completed", Some("failure")),
                "canceled" | "canceling" => ("completed", Some("cancelled")),
                "skipped" => ("completed", Some("skipped")),
                "manual" => ("completed", Some("neutral")),
                "running" => ("in_progress", None),
                _ => ("queued", None),
            };
            Check { name: st(j, "/name"), status: status.into(), conclusion: conclusion.map(str::to_string) }
        })
        .collect();
    dedup_checks(list)
}

pub fn merge_methods(project: &Value) -> Vec<String> {
    match st(project, "/squash_option").as_str() {
        "never" => vec!["merge".into()],
        "always" => vec!["squash".into()],
        _ => vec!["merge".into(), "squash".into()],
    }
}

fn bad() -> GitError {
    GitError::Failed("Unexpected answer from GitLab.".into())
}

fn get_ok(c: &Ctx, url: &str) -> Value {
    get_json(url, &c.auth).ok().filter(|(s, _)| (200..300).contains(s)).map(|(_, v)| v).unwrap_or(Value::Null)
}

/// Every page of a list (100 a page, at most 20 pages).
fn all_pages(c: &Ctx, url: &str) -> Option<Value> {
    let sep = if url.contains('?') { '&' } else { '?' };
    let mut out = vec![];
    for page in 1..=20 {
        let v = get_ok(c, &format!("{url}{sep}per_page=100&page={page}"));
        let Some(items) = v.as_array() else { return if page == 1 { None } else { Some(Value::Array(out)) } };
        let n = items.len();
        out.extend(items.iter().cloned());
        if n < 100 {
            break;
        }
    }
    Some(Value::Array(out))
}

fn diffs(c: &Ctx, number: u64) -> Vec<(PullFile, String)> {
    let v = all_pages(c, &format!("{}/merge_requests/{number}/diffs", c.api))
        .unwrap_or_else(|| get_ok(c, &format!("{}/merge_requests/{number}/changes", c.api)));
    parse_diffs(&v)
}

pub fn list(c: &Ctx) -> GitResult<Vec<PullSummary>> {
    let (s, v) = get_json(&format!("{}/merge_requests?state=opened&per_page=100", c.api), &c.auth)?;
    Ok(parse_list(&ok(s, v, "Listing merge requests")?, &c.host))
}

pub fn detail(c: &Ctx, number: u64) -> GitResult<PullDetail> {
    let (s, m) = get_json(&format!("{}/merge_requests/{number}", c.api), &c.auth)?;
    let m = ok(s, m, "Reading the merge request")?;
    let summary = summary(&m, &c.host).ok_or_else(bad)?;
    let pipeline = m.pointer("/head_pipeline/id").and_then(Value::as_u64);
    // a fork's pipeline runs in the fork's project
    let pipeline_project = m.pointer("/head_pipeline/project_id").and_then(Value::as_u64);
    let jobs_url = |p: u64| match pipeline_project {
        Some(id) => format!("https://{}/api/v4/projects/{id}/pipelines/{p}/jobs?per_page=100", c.host),
        None => format!("{}/pipelines/{p}/jobs?per_page=100", c.api),
    };
    let (files, notes, jobs, project) = std::thread::scope(|sc| {
        let f = sc.spawn(|| diffs(c, number));
        let n = sc.spawn(|| all_pages(c, &format!("{}/merge_requests/{number}/notes?sort=asc&order_by=created_at", c.api)).unwrap_or(Value::Null));
        let j = sc.spawn(|| pipeline.map(|p| get_ok(c, &jobs_url(p))).unwrap_or(Value::Null));
        let p = sc.spawn(|| get_ok(c, &c.api));
        (f.join().unwrap_or_default(), n.join().unwrap_or(Value::Null), j.join().unwrap_or(Value::Null), p.join().unwrap_or(Value::Null))
    });
    let (state, merged) = state(&m);
    let (mergeable, mergeable_state) = mergeable(&m);
    let files: Vec<PullFile> = files.into_iter().map(|(f, _)| f).collect();
    Ok(PullDetail {
        body: st(&m, "/description"),
        state,
        merged,
        mergeable,
        mergeable_state,
        additions: files.iter().map(|f| f.additions).sum(),
        deletions: files.iter().map(|f| f.deletions).sum(),
        summary,
        files,
        conversation: parse_notes(&notes, &c.host),
        checks: parse_jobs(&jobs),
        merge_methods: merge_methods(&project),
    })
}

pub fn diff(c: &Ctx, number: u64) -> GitResult<String> {
    let d = diffs(c, number);
    if d.is_empty() {
        return Err(GitError::Failed("GitLab returned no changes for this merge request.".into()));
    }
    Ok(d.into_iter().map(|(_, t)| t).collect::<Vec<_>>().join("\n"))
}

pub fn create(c: &Ctx, base: &str, head: &str, title: &str, body: &str, draft: bool) -> GitResult<PullSummary> {
    let title = if draft { format!("Draft: {title}") } else { title.to_string() };
    let req = json!({ "source_branch": head, "target_branch": base, "title": title, "description": body });
    let (s, v) = send_json("POST", &format!("{}/merge_requests", c.api), &c.auth, &req)?;
    summary(&ok(s, v, "Creating the merge request")?, &c.host).ok_or_else(bad)
}

pub fn merge(c: &Ctx, number: u64, method: &str) -> GitResult<()> {
    // merge exactly what was last read, so commits pushed meanwhile are not merged unseen
    let (s, m) = get_json(&format!("{}/merge_requests/{number}", c.api), &c.auth)?;
    let sha = st(&ok(s, m, "Reading the merge request")?, "/sha");
    let req = json!({ "squash": method == "squash", "sha": sha });
    let (s, v) = send_json("PUT", &format!("{}/merge_requests/{number}/merge", c.api), &c.auth, &req)?;
    ok(s, v, "Merging").map(|_| ())
}

pub fn close(c: &Ctx, number: u64) -> GitResult<()> {
    let (s, v) = send_json("PUT", &format!("{}/merge_requests/{number}", c.api), &c.auth, &json!({ "state_event": "close" }))?;
    ok(s, v, "Closing").map(|_| ())
}

pub fn comment(c: &Ctx, number: u64, body: &str) -> GitResult<()> {
    let (s, v) = send_json("POST", &format!("{}/merge_requests/{number}/notes", c.api), &c.auth, &json!({ "body": body }))?;
    ok(s, v, "Commenting").map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mr(iid: u64, fork: bool) -> Value {
        json!({
            "iid": iid, "title": "Add login", "draft": iid == 2, "web_url": format!("https://gitlab.com/g/app/-/merge_requests/{iid}"),
            "updated_at": "2026-12-14T10:00:00Z", "sha": "abc123",
            "author": {"username": "alice", "avatar_url": "/uploads/-/system/user/avatar/1/a.png"},
            "source_branch": "feat/login", "target_branch": "main",
            "source_project_id": if fork { 9 } else { 1 }, "target_project_id": 1
        })
    }

    #[test]
    fn lists_merge_requests_and_tells_forks_apart() {
        let l = parse_list(&json!([mr(1, false), mr(2, true)]), "gitlab.corp");
        assert_eq!((l[0].number, l[0].head.as_str(), l[0].base.as_str()), (1, "feat/login", "main"));
        assert!(l[0].same_repo && !l[0].draft);
        assert!(!l[1].same_repo && l[1].draft);
        assert_eq!(l[0].author_avatar, "https://gitlab.corp/uploads/-/system/user/avatar/1/a.png", "relative pictures get the host");
    }

    #[test]
    fn state_and_mergeability_in_githubs_words() {
        assert_eq!(state(&json!({"state": "merged"})), ("closed".into(), true));
        assert_eq!(state(&json!({"state": "opened"})), ("open".into(), false));
        assert_eq!(mergeable(&json!({"detailed_merge_status": "mergeable"})).0, Some(true));
        assert_eq!(mergeable(&json!({"detailed_merge_status": "checking"})).0, None);
        assert_eq!(mergeable(&json!({"detailed_merge_status": "ci_must_pass"})), (Some(false), "ci must pass".into()));
        assert_eq!(mergeable(&json!({"merge_status": "can_be_merged"})).0, Some(true), "older servers");
    }

    #[test]
    fn diffs_count_lines_and_become_one_unified_diff() {
        let v = json!([
            {"old_path": "a.rs", "new_path": "a.rs", "new_file": false, "deleted_file": false, "renamed_file": false, "diff": "@@ -1 +1,2 @@\n-x\n+y\n+z\n"},
            {"old_path": "b.rs", "new_path": "b.rs", "new_file": true, "diff": "@@ -0,0 +1 @@\n+n\n"}
        ]);
        let d = parse_diffs(&v);
        assert_eq!((d[0].0.additions, d[0].0.deletions, d[1].0.status.as_str()), (2, 1, "added"));
        assert!(d[0].1.starts_with("diff --git a/a.rs b/a.rs\n--- a/a.rs\n+++ b/a.rs\n@@"));
        assert!(d[1].1.contains("--- /dev/null\n+++ b/b.rs"), "new files come from /dev/null");
        assert_eq!(parse_diffs(&json!({"changes": [{"new_path": "c", "diff": ""}]})).len(), 1, "older /changes shape");
    }

    #[test]
    fn notes_keep_comments_and_approvals_only() {
        let v = json!([
            {"body": "approved this merge request", "system": true, "author": {"username": "carol"}, "created_at": "2026-12-14T11:00:00Z"},
            {"body": "added 1 commit", "system": true, "author": {"username": "alice"}, "created_at": "2026-12-14T10:00:00Z"},
            {"body": "looks good", "system": false, "author": {"username": "bob"}, "created_at": "2026-12-14T12:00:00Z"}
        ]);
        let n = parse_notes(&v, "gitlab.com");
        assert_eq!(n.len(), 2);
        assert_eq!((n[0].author.as_str(), n[0].state.as_deref()), ("carol", Some("APPROVED")));
        assert_eq!(n[1].body, "looks good");
    }

    #[test]
    fn jobs_become_checks() {
        let v = json!([
            {"name": "test", "status": "success"}, {"name": "lint", "status": "failed", "allow_failure": true},
            {"name": "build", "status": "running"}, {"name": "deploy", "status": "manual"}, {"name": "e2e", "status": "failed"}
        ]);
        let c = parse_jobs(&v);
        let got: Vec<_> = c.iter().map(|c| c.conclusion.as_deref()).collect();
        assert_eq!(got, vec![Some("success"), Some("neutral"), None, Some("neutral"), Some("failure")]);
    }

    #[test]
    fn squash_setting_decides_the_methods() {
        assert_eq!(merge_methods(&json!({"squash_option": "never"})), vec!["merge"]);
        assert_eq!(merge_methods(&json!({"squash_option": "always"})), vec!["squash"]);
        assert_eq!(merge_methods(&json!({"squash_option": "default_on"})), vec!["merge", "squash"]);
    }
}
