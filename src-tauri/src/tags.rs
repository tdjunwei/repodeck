//! Tags of a repo, and its GitHub releases (with the repo's profile account).

use crate::accounts::providers::{get_json, ok};
use crate::git::{self, GitResult};
use serde::Serialize;
use serde_json::Value;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Tag {
    pub name: String,
    /// The commit the tag points at (peeled for annotated tags).
    pub sha: String,
    pub annotated: bool,
    pub time: i64,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Release {
    pub tag: String,
    pub name: String,
    pub draft: bool,
    pub prerelease: bool,
    pub published_at: String,
    pub url: String,
    pub body: String,
    pub author: String,
    pub assets: Vec<String>,
}

const FORMAT: &str = "%(refname:short)%00%(objectname)%00%(*objectname)%00%(creatordate:unix)%00%(contents:subject)";

pub fn parse_tags(raw: &str) -> Vec<Tag> {
    raw.lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split('\0').collect();
            if f.len() < 5 || f[0].is_empty() {
                return None;
            }
            let annotated = !f[2].is_empty();
            Some(Tag {
                name: f[0].to_string(),
                sha: if annotated { f[2] } else { f[1] }.to_string(),
                annotated,
                time: f[3].parse().unwrap_or(0),
                message: f[4].to_string(),
            })
        })
        .collect()
}

/// Newest first.
pub fn list(repo: &str) -> GitResult<Vec<Tag>> {
    let fmt = format!("--format={FORMAT}");
    let out = git::run(repo, &["for-each-ref", "--sort=-creatordate", &fmt, "refs/tags"])?;
    Ok(parse_tags(&out))
}

pub fn parse_releases(v: &Value) -> Vec<Release> {
    let s = |r: &Value, k: &str| r.get(k).and_then(Value::as_str).unwrap_or_default().to_string();
    v.as_array()
        .into_iter()
        .flatten()
        .map(|r| {
            let tag = s(r, "tag_name");
            let name = s(r, "name");
            Release {
                name: if name.trim().is_empty() { tag.clone() } else { name },
                tag,
                draft: r.get("draft").and_then(Value::as_bool).unwrap_or(false),
                prerelease: r.get("prerelease").and_then(Value::as_bool).unwrap_or(false),
                published_at: s(r, "published_at"),
                url: s(r, "html_url"),
                body: s(r, "body"),
                author: r.pointer("/author/login").and_then(Value::as_str).unwrap_or_default().to_string(),
                assets: r
                    .get("assets")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(|a| a.get("name").and_then(Value::as_str).map(str::to_string))
                    .collect(),
            }
        })
        .collect()
}

/// GitHub releases, newest first; errors say why (not on GitHub, no account).
pub fn releases(repo: &str) -> GitResult<Vec<Release>> {
    let (auth, slug) = crate::accounts::service::github_for_repo(repo)?;
    let (st, v) = get_json(&format!("https://api.github.com/repos/{slug}/releases?per_page=100"), &auth)?;
    Ok(parse_releases(&ok(st, v, "Listing releases")?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn tags_point_at_their_commit_annotated_or_not() {
        let raw = "v1.1\x00aaa\x00ccc\x001700000100\x00Release 1.1\n\
                   v1.0\x00bbb\x00\x001700000000\x00fix login\n";
        let tags = parse_tags(raw);
        assert_eq!(tags.len(), 2);
        assert_eq!((tags[0].name.as_str(), tags[0].sha.as_str(), tags[0].annotated), ("v1.1", "ccc", true));
        assert_eq!((tags[1].name.as_str(), tags[1].sha.as_str(), tags[1].annotated), ("v1.0", "bbb", false));
        assert_eq!(tags[1].time, 1700000000);
        assert_eq!(tags[0].message, "Release 1.1");
    }

    #[test]
    fn releases_keep_tag_name_kind_and_notes() {
        let v = json!([
            {"tag_name": "v0.3.0", "name": "RepoDeck 0.3.0", "draft": false, "prerelease": false,
             "published_at": "2026-12-14T13:50:00Z", "html_url": "https://github.com/o/r/releases/tag/v0.3.0",
             "body": "notes", "author": {"login": "me"}, "assets": [{"name": "a.dmg", "download_count": 3}]},
            {"tag_name": "v0.4.0-beta", "name": "", "draft": true, "prerelease": true, "published_at": null,
             "html_url": "u", "body": null, "author": null, "assets": []}
        ]);
        let r = parse_releases(&v);
        assert_eq!(r.len(), 2);
        assert_eq!(r[0].tag, "v0.3.0");
        assert_eq!(r[0].name, "RepoDeck 0.3.0");
        assert_eq!(r[0].assets, vec!["a.dmg"]);
        assert!(r[1].draft && r[1].prerelease);
        assert_eq!(r[1].name, "v0.4.0-beta", "an unnamed release shows its tag");
        assert_eq!(r[1].body, "");
    }
}
