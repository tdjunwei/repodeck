//! Jira Cloud and Data Center: the issues assigned to me, and one issue by key.
//! Read-only: RepoDeck never changes anything in Jira.

use crate::accounts::providers::{get_json, ok};
use crate::accounts::service::{jira_for_repo, JiraSite};
use crate::git::{GitError, GitResult};
use serde::Serialize;
use serde_json::Value;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Issue {
    pub key: String,
    pub summary: String,
    pub status: String,
    /// new, indeterminate or done
    pub status_category: String,
    pub issue_type: String,
    pub priority: String,
    pub assignee: String,
    pub reporter: String,
    pub updated: String,
    /// Plain text (Jira wiki markup on both Cloud and Data Center).
    pub description: String,
    pub url: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MyIssues {
    /// The repo's profile has a Jira account.
    pub connected: bool,
    pub issues: Vec<Issue>,
}

const FIELDS: &str = "summary,status,issuetype,priority,assignee,reporter,updated,description";
const MINE: &str = "assignee = currentUser() AND statusCategory != Done ORDER BY updated DESC";

fn st(v: &Value, ptr: &str) -> String {
    v.pointer(ptr).and_then(Value::as_str).unwrap_or_default().to_string()
}

pub fn parse_issue(v: &Value, root: &str) -> Option<Issue> {
    let key = v.get("key")?.as_str()?.to_string();
    let f = v.get("fields").cloned().unwrap_or(Value::Null);
    Some(Issue {
        summary: st(&f, "/summary"),
        status: st(&f, "/status/name"),
        status_category: st(&f, "/status/statusCategory/key"),
        issue_type: st(&f, "/issuetype/name"),
        priority: st(&f, "/priority/name"),
        assignee: st(&f, "/assignee/displayName"),
        reporter: st(&f, "/reporter/displayName"),
        updated: st(&f, "/updated"),
        // v2 gives text; a v3 document (Cloud search) is left out of the list view
        description: f.get("description").and_then(Value::as_str).unwrap_or_default().to_string(),
        url: format!("{}/browse/{key}", root.trim_end_matches('/')),
        key,
    })
}

pub fn parse_search(v: &Value, root: &str) -> Vec<Issue> {
    v.get("issues").and_then(Value::as_array).into_iter().flatten().filter_map(|i| parse_issue(i, root)).collect()
}

/// "ABC-123" from a branch name such as "feature/abc-123-login" (upper-cased).
pub fn key_in_branch(branch: &str) -> Option<String> {
    let b = branch.rsplit('/').next().unwrap_or(branch);
    let bytes = b.as_bytes();
    for start in 0..bytes.len() {
        if start > 0 && bytes[start - 1].is_ascii_alphanumeric() {
            continue;
        }
        let mut i = start;
        if i >= bytes.len() || !bytes[i].is_ascii_alphabetic() {
            continue;
        }
        while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
            i += 1;
        }
        if i + 1 < bytes.len() && bytes[i] == b'-' && bytes[i + 1].is_ascii_digit() {
            let mut j = i + 1;
            while j < bytes.len() && bytes[j].is_ascii_digit() {
                j += 1;
            }
            if j == bytes.len() || !bytes[j].is_ascii_alphanumeric() {
                return Some(b[start..j].to_uppercase());
            }
        }
    }
    None
}

fn search_url(site: &JiraSite) -> String {
    let q = crate::pulls::encode_all(MINE);
    if site.cloud {
        // Cloud retired /search for the enhanced /search/jql
        format!("{}/rest/api/3/search/jql?jql={q}&fields={FIELDS}&maxResults=50", site.root)
    } else {
        format!("{}/rest/api/2/search?jql={q}&fields={FIELDS}&maxResults=50", site.root)
    }
}

pub fn my_issues(repo: &str) -> GitResult<MyIssues> {
    let sites = jira_for_repo(repo)?;
    let mut issues = vec![];
    for site in &sites {
        let (s, v) = get_json(&search_url(site), &site.auth)?;
        let mut found = parse_search(&ok(s, v, "Listing your Jira issues")?, &site.root);
        // Cloud's v3 search returns descriptions as documents; the detail view asks v2
        for i in &mut found {
            i.description.clear();
        }
        issues.extend(found);
    }
    Ok(MyIssues { connected: !sites.is_empty(), issues })
}

pub fn issue(repo: &str, key: &str) -> GitResult<Issue> {
    let key = key.trim().to_uppercase();
    if key_in_branch(&key).as_deref() != Some(key.as_str()) {
        return Err(GitError::Failed(format!("{key} is not a Jira issue key.")));
    }
    let sites = jira_for_repo(repo)?;
    if sites.is_empty() {
        return Err(GitError::Failed("Connect a Jira account to this repo's profile (Settings → Profiles).".into()));
    }
    let mut last = None;
    for site in &sites {
        let (s, v) = get_json(&format!("{}/rest/api/2/issue/{key}?fields={FIELDS}", site.root), &site.auth)?;
        match ok(s, v, &format!("Reading {key}")) {
            Ok(v) => return parse_issue(&v, &site.root).ok_or_else(|| GitError::Failed("Unexpected answer from Jira.".into())),
            Err(e) => last = Some(e),
        }
    }
    Err(last.unwrap_or_else(|| GitError::Failed(format!("{key} was not found."))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn issues_from_a_search() {
        let v = json!({"issues": [{
            "key": "PAY-42",
            "fields": {
                "summary": "Refund fails for JCB", "updated": "2026-12-14T10:00:00.000+0800",
                "status": {"name": "In Progress", "statusCategory": {"key": "indeterminate"}},
                "issuetype": {"name": "Bug"}, "priority": {"name": "High"},
                "assignee": {"displayName": "Jun Wei"}, "reporter": {"displayName": "Rangga"},
                "description": "Steps:\n# pay\n# refund"
            }
        }, {"id": "no key"}]});
        let list = parse_search(&v, "https://acme.atlassian.net/");
        assert_eq!(list.len(), 1);
        let i = &list[0];
        assert_eq!((i.key.as_str(), i.status_category.as_str(), i.issue_type.as_str()), ("PAY-42", "indeterminate", "Bug"));
        assert_eq!(i.url, "https://acme.atlassian.net/browse/PAY-42");
        assert!(i.description.starts_with("Steps:"));
    }

    #[test]
    fn a_v3_description_document_is_not_text() {
        let v = json!({"key": "A-1", "fields": {"description": {"type": "doc", "content": []}}});
        assert_eq!(parse_issue(&v, "https://x").unwrap().description, "");
    }

    #[test]
    fn issue_keys_in_branch_names() {
        assert_eq!(key_in_branch("feature/PAY-42-refund-jcb").as_deref(), Some("PAY-42"));
        assert_eq!(key_in_branch("bugfix/pay-42").as_deref(), Some("PAY-42"));
        assert_eq!(key_in_branch("PAY2_X-7").as_deref(), Some("PAY2_X-7"));
        assert_eq!(key_in_branch("release/1.2-3"), None);
        assert_eq!(key_in_branch("main"), None);
        assert_eq!(key_in_branch("feature/utf-8-fix").as_deref(), Some("UTF-8"), "looks like a key: the lookup will say if it isn't one");
    }

    #[test]
    fn search_urls_per_kind() {
        let cloud = JiraSite { root: "https://acme.atlassian.net".into(), auth: String::new(), cloud: true };
        let dc = JiraSite { root: "https://jira.corp/jira".into(), auth: String::new(), cloud: false };
        assert!(search_url(&cloud).starts_with("https://acme.atlassian.net/rest/api/3/search/jql?jql=assignee%20%3D%20currentUser%28%29"));
        assert!(search_url(&dc).starts_with("https://jira.corp/jira/rest/api/2/search?jql="));
    }
}
