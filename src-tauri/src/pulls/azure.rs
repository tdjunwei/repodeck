//! Azure DevOps pull requests (REST 7.1).

use super::{dedup_checks, st, Check, Ctx, PullComment, PullDetail, PullFile, PullSummary};
use crate::accounts::providers::{get_json, ok, send_json};
use crate::git::{self, GitError, GitResult};
use serde_json::{json, Value};

const V: &str = "api-version=7.1";

fn bad() -> GitError {
    GitError::Failed("Unexpected answer from Azure DevOps.".into())
}

fn get_ok(c: &Ctx, url: &str) -> Value {
    get_json(url, &c.auth).ok().filter(|(s, _)| (200..300).contains(s)).map(|(_, v)| v).unwrap_or(Value::Null)
}

fn items(v: &Value) -> impl Iterator<Item = &Value> {
    v.get("value").and_then(Value::as_array).into_iter().flatten()
}

fn short(r: &str) -> String {
    r.strip_prefix("refs/heads/").unwrap_or(r).to_string()
}

/// The web page of a pull request: https://dev.azure.com/<org>/<project>/_git/<repo>/pullrequest/<n>
pub fn web_url(slug: &str, number: u64) -> String {
    format!("https://dev.azure.com/{slug}/pullrequest/{number}")
}

pub fn summary(p: &Value, slug: &str) -> Option<PullSummary> {
    let number = p.get("pullRequestId")?.as_u64()?;
    let author = { let u = st(p, "/createdBy/uniqueName"); if u.is_empty() { st(p, "/createdBy/displayName") } else { u } };
    Some(PullSummary {
        number,
        title: st(p, "/title"),
        author,
        // Azure's pictures need the token, which an <img> can't send
        author_avatar: String::new(),
        head: short(&st(p, "/sourceRefName")),
        head_owner: st(p, "/forkSource/repository/project/name"),
        head_sha: st(p, "/lastMergeSourceCommit/commitId"),
        same_repo: p.get("forkSource").is_none_or(Value::is_null),
        base: short(&st(p, "/targetRefName")),
        draft: p.get("isDraft").and_then(Value::as_bool).unwrap_or(false),
        url: web_url(slug, number),
        updated_at: { let c = st(p, "/closedDate"); if c.is_empty() { st(p, "/creationDate") } else { c } },
    })
}

/// (state, merged, mergeable, why)
pub fn status(p: &Value) -> (String, bool, Option<bool>, String) {
    let (state, merged) = match st(p, "/status").as_str() {
        "completed" => ("closed", true),
        "abandoned" => ("closed", false),
        _ => ("open", false),
    };
    let ms = st(p, "/mergeStatus");
    let mergeable = match ms.as_str() {
        "succeeded" => Some(true),
        "conflicts" | "rejectedByPolicy" | "failure" => Some(false),
        _ => None,
    };
    (state.into(), merged, mergeable, ms)
}

pub fn files(v: &Value) -> Vec<PullFile> {
    v.get("changeEntries")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|e| !e.pointer("/item/isFolder").and_then(Value::as_bool).unwrap_or(false))
        .map(|e| {
            let t = st(e, "/changeType");
            let status = if t.contains("add") {
                "added"
            } else if t.contains("delete") {
                "removed"
            } else if t.contains("rename") {
                "renamed"
            } else {
                "modified"
            };
            PullFile { filename: st(e, "/item/path").trim_start_matches('/').to_string(), status: status.into(), additions: 0, deletions: 0 }
        })
        .collect()
}

/// Human comments from the threads, plus each reviewer's vote.
pub fn conversation(pr: &Value, threads: &Value) -> Vec<PullComment> {
    let mut out = vec![];
    for t in items(threads) {
        for c in t.get("comments").and_then(Value::as_array).into_iter().flatten() {
            if st(c, "/commentType") != "text" || c.get("isDeleted").and_then(Value::as_bool).unwrap_or(false) {
                continue;
            }
            out.push(PullComment {
                author: st(c, "/author/uniqueName"),
                author_avatar: String::new(),
                body: st(c, "/content"),
                at: st(c, "/publishedDate"),
                state: None,
            });
        }
    }
    for r in pr.get("reviewers").and_then(Value::as_array).into_iter().flatten() {
        let state = match r.get("vote").and_then(Value::as_i64).unwrap_or(0) {
            v if v >= 5 => "APPROVED",
            v if v <= -5 => "CHANGES_REQUESTED",
            _ => continue,
        };
        // votes carry no time: list them after the comments
        out.push(PullComment { author: st(r, "/uniqueName"), author_avatar: String::new(), body: String::new(), at: "~".into(), state: Some(state.into()) });
    }
    out.sort_by(|a, b| a.at.cmp(&b.at));
    for c in out.iter_mut().filter(|c| c.at == "~") {
        c.at.clear();
    }
    out
}

/// Branch policies (build validation, reviewers, ...) as checks.
pub fn policy_checks(v: &Value) -> Vec<Check> {
    items(v)
        .map(|e| {
            let name = st(e, "/configuration/type/displayName");
            let (status, conclusion) = match st(e, "/status").as_str() {
                "approved" => ("completed", Some("success")),
                "rejected" | "broken" => ("completed", Some("failure")),
                "notApplicable" => ("completed", Some("skipped")),
                "queued" => ("queued", None),
                _ => ("in_progress", None),
            };
            Check { name: if name.is_empty() { "Policy".into() } else { name }, status: status.into(), conclusion: conclusion.map(str::to_string) }
        })
        .collect()
}

pub fn checks(v: &Value) -> Vec<Check> {
    dedup_checks(
        items(v)
            .map(|s| {
                let name = { let g = st(s, "/context/genre"); let n = st(s, "/context/name"); if g.is_empty() { n } else { format!("{g}/{n}") } };
                let (status, conclusion) = match st(s, "/state").as_str() {
                    "succeeded" => ("completed", Some("success")),
                    "failed" | "error" => ("completed", Some("failure")),
                    "notApplicable" => ("completed", Some("skipped")),
                    _ => ("in_progress", None),
                };
                Check { name, status: status.into(), conclusion: conclusion.map(str::to_string) }
            })
            .collect(),
    )
}

/// RepoDeck's method names -> Azure's merge strategies.
pub fn strategy(method: &str) -> &'static str {
    match method {
        "squash" => "squash",
        "rebase" => "rebase",
        _ => "noFastForward",
    }
}

fn get_pr(c: &Ctx, number: u64) -> GitResult<Value> {
    let (s, p) = get_json(&format!("{}/pullrequests/{number}?{V}", c.api), &c.auth)?;
    ok(s, p, "Reading the pull request")
}

pub fn list(c: &Ctx) -> GitResult<Vec<PullSummary>> {
    let (s, v) = get_json(&format!("{}/pullrequests?searchCriteria.status=active&$top=100&{V}", c.api), &c.auth)?;
    Ok(items(&ok(s, v, "Listing pull requests")?).filter_map(|p| summary(p, &c.slug)).collect())
}

pub fn detail(c: &Ctx, number: u64) -> GitResult<PullDetail> {
    let p = get_pr(c, number)?;
    let summary = summary(&p, &c.slug).ok_or_else(bad)?;
    let base = format!("{}/pullrequests/{number}", c.api);
    let (changes, threads, statuses) = std::thread::scope(|sc| {
        let f = sc.spawn(|| {
            let its = get_ok(c, &format!("{base}/iterations?{V}"));
            let last = items(&its).filter_map(|i| i.get("id").and_then(Value::as_u64)).max();
            last.map(|n| get_ok(c, &format!("{base}/iterations/{n}/changes?$top=1000&{V}"))).unwrap_or(Value::Null)
        });
        let t = sc.spawn(|| get_ok(c, &format!("{base}/threads?{V}")));
        let k = sc.spawn(|| get_ok(c, &format!("{base}/statuses?{V}")));
        let e = sc.spawn(|| {
            // policies live on the project: .../<org>/<project>/_apis/policy/evaluations
            let project_id = st(&p, "/repository/project/id");
            let root = c.api.split("/_apis/").next().unwrap_or_default();
            if project_id.is_empty() {
                return Value::Null;
            }
            let artifact = format!("vstfs:///CodeReview/CodeReviewId/{project_id}/{number}");
            get_ok(c, &format!("{root}/_apis/policy/evaluations?artifactId={}&api-version=7.1-preview.1", super::encode_all(&artifact)))
        });
        let mut k = checks(&k.join().unwrap_or(Value::Null));
        k.extend(policy_checks(&e.join().unwrap_or(Value::Null)));
        (f.join().unwrap_or(Value::Null), t.join().unwrap_or(Value::Null), super::dedup_checks(k))
    });
    let (state, merged, mergeable, mergeable_state) = status(&p);
    Ok(PullDetail {
        body: st(&p, "/description"),
        state,
        merged,
        mergeable,
        mergeable_state,
        additions: 0,
        deletions: 0,
        summary,
        files: files(&changes),
        conversation: conversation(&p, &threads),
        checks: statuses,
        merge_methods: vec!["merge".into(), "squash".into(), "rebase".into()],
    })
}

/// Azure has no unified diff API: fetch both sides and let git compute it.
pub fn diff(c: &Ctx, repo: &str, number: u64) -> GitResult<String> {
    crate::trust::fetch(repo)?; // the only review that has git do something
    let p = get_pr(c, number)?;
    let (src, dst) = (st(&p, "/lastMergeSourceCommit/commitId"), st(&p, "/lastMergeTargetCommit/commitId"));
    if src.is_empty() || dst.is_empty() {
        return Err(GitError::Failed("Azure DevOps hasn't computed this pull request's commits yet.".into()));
    }
    let (sref, tref) = (st(&p, "/sourceRefName"), st(&p, "/targetRefName"));
    if p.get("forkSource").is_none_or(Value::is_null) {
        git::run_network(repo, "origin", &["fetch", "origin", &sref, &tref])?;
    } else {
        git::run_network(repo, "origin", &["fetch", "origin", &tref, &format!("refs/pull/{number}/merge")]).map_err(|_| {
            GitError::Failed("Azure DevOps keeps no merge result for this pull request from a fork (it may have conflicts), so it can't be reviewed here.".into())
        })?;
    }
    git::run_looking(repo, "diff", &[&format!("{dst}...{src}")])
}

pub fn create(c: &Ctx, base: &str, head: &str, title: &str, body: &str, draft: bool) -> GitResult<PullSummary> {
    let req = json!({
        "sourceRefName": format!("refs/heads/{head}"), "targetRefName": format!("refs/heads/{base}"),
        "title": title, "description": body, "isDraft": draft
    });
    let (s, v) = send_json("POST", &format!("{}/pullrequests?{V}", c.api), &c.auth, &req)?;
    summary(&ok(s, v, "Creating the pull request")?, &c.slug).ok_or_else(bad)
}

pub fn merge(c: &Ctx, number: u64, method: &str, seen: &str) -> GitResult<()> {
    super::still_at(&st(&get_pr(c, number)?, "/lastMergeSourceCommit/commitId"), seen)?;
    let req = json!({
        "status": "completed",
        "lastMergeSourceCommit": { "commitId": seen },
        "completionOptions": { "mergeStrategy": strategy(method) }
    });
    let (s, v) = send_json("PATCH", &format!("{}/pullrequests/{number}?{V}", c.api), &c.auth, &req)?;
    completed(&ok(s, v, "Completing")?)
}

/// Azure accepts the request even when policies or conflicts hold the merge back.
pub fn completed(v: &Value) -> GitResult<()> {
    let why = st(v, "/mergeFailureMessage");
    if !why.is_empty() {
        return Err(GitError::Failed(format!("Azure DevOps couldn't merge: {why}")));
    }
    match st(v, "/status").as_str() {
        "completed" | "" => Ok(()),
        _ => Err(GitError::Failed(
            "Azure DevOps will complete this pull request once its policies pass (auto-complete isn't set by RepoDeck). Check it on Azure DevOps.".into(),
        )),
    }
}

pub fn close(c: &Ctx, number: u64) -> GitResult<()> {
    let (s, v) = send_json("PATCH", &format!("{}/pullrequests/{number}?{V}", c.api), &c.auth, &json!({ "status": "abandoned" }))?;
    ok(s, v, "Abandoning").map(|_| ())
}

pub fn comment(c: &Ctx, number: u64, body: &str) -> GitResult<()> {
    let req = json!({ "comments": [{ "parentCommentId": 0, "content": body, "commentType": 1 }], "status": 1 });
    let (s, v) = send_json("POST", &format!("{}/pullrequests/{number}/threads?{V}", c.api), &c.auth, &req)?;
    ok(s, v, "Commenting").map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pull_requests_in_githubs_words() {
        let p = json!({
            "pullRequestId": 12, "title": "Login", "isDraft": false, "status": "active", "mergeStatus": "conflicts",
            "createdBy": {"displayName": "Alice", "uniqueName": "alice@corp.com"},
            "sourceRefName": "refs/heads/feat/login", "targetRefName": "refs/heads/main",
            "lastMergeSourceCommit": {"commitId": "abc"}, "creationDate": "2026-12-14T10:00:00Z",
            "reviewers": [{"uniqueName": "carol@corp.com", "vote": 10}, {"uniqueName": "dan@corp.com", "vote": 0}, {"uniqueName": "erin@corp.com", "vote": -10}]
        });
        let s = summary(&p, "contoso/Shop/_git/web").unwrap();
        assert_eq!((s.head.as_str(), s.base.as_str(), s.author.as_str()), ("feat/login", "main", "alice@corp.com"));
        assert!(s.same_repo);
        assert_eq!(s.url, "https://dev.azure.com/contoso/Shop/_git/web/pullrequest/12");
        assert_eq!(status(&p), ("open".into(), false, Some(false), "conflicts".into()));
        assert!(status(&json!({"status": "completed"})).1);

        let threads = json!({"value": [{"comments": [
            {"commentType": "system", "content": "Alice updated the PR", "publishedDate": "2026-12-14T10:05:00Z", "author": {"uniqueName": "alice@corp.com"}},
            {"commentType": "text", "content": "Why?", "publishedDate": "2026-12-14T11:00:00Z", "author": {"uniqueName": "bob@corp.com"}}
        ]}]});
        let conv = conversation(&p, &threads);
        let got: Vec<_> = conv.iter().map(|c| (c.author.as_str(), c.state.as_deref())).collect();
        assert_eq!(got, vec![("bob@corp.com", None), ("carol@corp.com", Some("APPROVED")), ("erin@corp.com", Some("CHANGES_REQUESTED"))]);
        assert!(conv[1].at.is_empty());
    }

    #[test]
    fn changes_statuses_and_strategies() {
        let f = files(&json!({"changeEntries": [
            {"changeType": "edit", "item": {"path": "/src/a.cs"}}, {"changeType": "add", "item": {"path": "/src", "isFolder": true}},
            {"changeType": "delete, sourceRename", "item": {"path": "/old.cs"}}
        ]}));
        assert_eq!(f.len(), 2, "folders are not files");
        assert_eq!((f[0].filename.as_str(), f[1].status.as_str()), ("src/a.cs", "removed"));
        let k = checks(&json!({"value": [{"state": "succeeded", "context": {"genre": "ci", "name": "build"}}, {"state": "pending", "context": {"name": "deploy"}}]}));
        assert_eq!((k[0].name.as_str(), k[0].conclusion.as_deref(), k[1].conclusion.as_deref()), ("ci/build", Some("success"), None));
        assert_eq!(strategy("merge"), "noFastForward");
        let p = policy_checks(&json!({"value": [{"status": "rejected", "configuration": {"type": {"displayName": "Build"}}}, {"status": "running", "configuration": {"type": {"displayName": "Minimum number of reviewers"}}}]}));
        assert_eq!((p[0].name.as_str(), p[0].conclusion.as_deref(), p[1].conclusion.as_deref()), ("Build", Some("failure"), None));
        assert!(completed(&json!({"status": "completed"})).is_ok());
        assert!(completed(&json!({"status": "active"})).is_err(), "held back by policies");
        assert!(completed(&json!({"status": "active", "mergeFailureMessage": "conflicts"})).unwrap_err().to_string().contains("conflicts"));
    }
}
