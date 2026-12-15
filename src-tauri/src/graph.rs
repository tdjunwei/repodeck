//! Commit history plus the lane layout used to draw the graph.
//!
//! Each row gets the column of its node and the line segments to draw in its
//! upper half (row top -> node height) and lower half (node height -> row bottom).
//! Columns are stable: a lane keeps its column until it ends, which keeps the
//! picture calm while scrolling.

use serde::Serialize;

use crate::git::{self, GitResult};

const FIELD: char = '\u{1f}';
const RECORD: char = '\u{1e}';

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Commit {
    pub sha: String,
    pub parents: Vec<String>,
    pub author: String,
    pub email: String,
    pub time: i64,
    pub subject: String,
    /// Raw decoration refs, e.g. ["HEAD -> main", "origin/main", "tag: v1.0"].
    pub refs: Vec<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Segment {
    pub from: usize,
    pub to: usize,
    pub color: usize,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GraphRow {
    pub commit: Commit,
    pub col: usize,
    pub color: usize,
    /// Segments from the top of the row down to node height.
    pub up: Vec<Segment>,
    /// Segments from node height down to the bottom of the row.
    pub down: Vec<Segment>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Graph {
    pub rows: Vec<GraphRow>,
    pub width: usize,
    pub truncated: bool,
}

pub fn log_format() -> String {
    format!("--format=%H{f}%P{f}%an{f}%ae{f}%at{f}%D{f}%s{r}", f = FIELD, r = RECORD)
}

pub fn parse_log(raw: &str) -> Vec<Commit> {
    raw.split(RECORD)
        .map(|r| r.trim_start_matches('\n'))
        .filter(|r| !r.trim().is_empty())
        .filter_map(|r| {
            let f: Vec<&str> = r.splitn(7, FIELD).collect();
            if f.len() < 7 {
                return None;
            }
            Some(Commit {
                sha: f[0].to_string(),
                parents: f[1].split_whitespace().map(str::to_string).collect(),
                author: f[2].to_string(),
                email: f[3].to_string(),
                time: f[4].parse().unwrap_or(0),
                refs: f[5]
                    .split(", ")
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .collect(),
                subject: f[6].trim_end().to_string(),
            })
        })
        .collect()
}

#[derive(Clone)]
struct Lane {
    /// The commit this lane is waiting to reach.
    target: String,
    color: usize,
}

pub fn layout(commits: Vec<Commit>) -> (Vec<GraphRow>, usize) {
    let mut lanes: Vec<Option<Lane>> = Vec::new();
    let mut next_color = 0usize;
    let mut width = 0usize;
    let mut rows = Vec::with_capacity(commits.len());

    let alloc = |lanes: &mut Vec<Option<Lane>>, target: String, color: usize| -> usize {
        if let Some(i) = lanes.iter().position(Option::is_none) {
            lanes[i] = Some(Lane { target, color });
            i
        } else {
            lanes.push(Some(Lane { target, color }));
            lanes.len() - 1
        }
    };

    for commit in commits {
        // Which lanes were waiting for this commit?
        let waiting: Vec<usize> = lanes
            .iter()
            .enumerate()
            .filter(|(_, l)| l.as_ref().is_some_and(|l| l.target == commit.sha))
            .map(|(i, _)| i)
            .collect();

        let (col, color) = match waiting.first() {
            Some(&i) => (i, lanes[i].as_ref().unwrap().color),
            None => {
                // A branch tip nobody pointed at yet: start a new lane.
                let c = next_color;
                next_color += 1;
                let i = alloc(&mut lanes, commit.sha.clone(), c);
                (i, c)
            }
        };

        // Upper half: every lane that existed above this row.
        let mut up = Vec::new();
        for (i, lane) in lanes.iter().enumerate() {
            if let Some(l) = lane {
                if waiting.contains(&i) {
                    up.push(Segment { from: i, to: col, color: l.color });
                } else if l.target != commit.sha {
                    up.push(Segment { from: i, to: i, color: l.color });
                }
            }
        }

        // Lanes that merged into this node end here.
        for &i in waiting.iter().skip(1) {
            lanes[i] = None;
        }

        // The node's own lane continues to the first parent (or ends at a root).
        let mut down = Vec::new();
        let mut parents = commit.parents.iter();
        match parents.next() {
            Some(first) => {
                lanes[col] = Some(Lane { target: first.clone(), color });
                down.push(Segment { from: col, to: col, color });
            }
            None => lanes[col] = None,
        }
        // Extra parents of a merge: join an existing lane or open a new one.
        let mut opened = Vec::new();
        for p in parents {
            let existing = lanes
                .iter()
                .position(|l| l.as_ref().is_some_and(|l| &l.target == p));
            let (target, c) = match existing {
                Some(i) => (i, lanes[i].as_ref().unwrap().color),
                None => {
                    let c = next_color;
                    next_color += 1;
                    let i = alloc(&mut lanes, p.clone(), c);
                    opened.push(i);
                    (i, c)
                }
            };
            down.push(Segment { from: col, to: target, color: c });
        }
        // Lower half: pass-through for every other live lane that came from above.
        for (i, lane) in lanes.iter().enumerate() {
            if i == col || opened.contains(&i) {
                continue;
            }
            if let Some(l) = lane {
                down.push(Segment { from: i, to: i, color: l.color });
            }
        }

        while matches!(lanes.last(), Some(None)) {
            lanes.pop();
        }
        let used = up
            .iter()
            .chain(down.iter())
            .map(|s| s.from.max(s.to) + 1)
            .max()
            .unwrap_or(0)
            .max(col + 1);
        width = width.max(used);
        rows.push(GraphRow { commit, col, color, up, down });
    }
    (rows, width)
}

pub fn load(repo: &str, limit: usize) -> GitResult<Graph> {
    let fmt = log_format();
    let n = format!("-n{}", limit + 1);
    let raw = git::run(repo, &["log", "--exclude=refs/repodeck/*", "--all", "--decorate-refs-exclude=refs/repodeck", "--topo-order", "--decorate=full", &n, &fmt])
        .or_else(|e| {
            // An empty repo has no HEAD; show an empty graph instead of an error.
            if git::succeeds(repo, &["rev-parse", "--verify", "HEAD"]) {
                Err(e)
            } else {
                Ok(String::new())
            }
        })?;
    let mut commits = parse_log(&raw);
    let truncated = commits.len() > limit;
    commits.truncate(limit);
    for c in &mut commits {
        c.refs = c
            .refs
            .iter()
            .filter(|r| !is_remote_head(r))
            .map(|r| shorten_ref(r))
            .collect();
    }
    let (rows, width) = layout(commits);
    Ok(Graph { rows, width, truncated })
}

/// `refs/remotes/origin/HEAD` only says which branch is the remote's default;
/// it is not a branch, so GitKraken hides it and so do we.
fn is_remote_head(r: &str) -> bool {
    r.strip_prefix("refs/remotes/")
        .is_some_and(|rest| rest.ends_with("/HEAD"))
        || (r.starts_with("refs/remotes/") && r.contains("/HEAD -> "))
}

/// "HEAD -> refs/heads/main" -> "HEAD -> main", "refs/remotes/origin/x" -> "origin/x",
/// "tag: refs/tags/v1" -> "tag: v1".
fn shorten_ref(r: &str) -> String {
    let strip = |s: &str| {
        s.strip_prefix("refs/heads/")
            .or_else(|| s.strip_prefix("refs/remotes/"))
            .or_else(|| s.strip_prefix("refs/tags/"))
            .unwrap_or(s)
            .to_string()
    };
    if let Some(rest) = r.strip_prefix("HEAD -> ") {
        format!("HEAD -> {}", strip(rest))
    } else if let Some(rest) = r.strip_prefix("tag: ") {
        format!("tag: {}", strip(rest))
    } else {
        strip(r)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(sha: &str, parents: &[&str]) -> Commit {
        Commit {
            sha: sha.into(),
            parents: parents.iter().map(|p| p.to_string()).collect(),
            author: "a".into(),
            email: "a@x".into(),
            time: 0,
            subject: sha.into(),
            refs: vec![],
        }
    }

    #[test]
    fn linear_history_stays_in_one_column() {
        let (rows, width) = layout(vec![c("c3", &["c2"]), c("c2", &["c1"]), c("c1", &[])]);
        assert_eq!(width, 1);
        assert!(rows.iter().all(|r| r.col == 0));
        assert!(rows[0].up.is_empty(), "tip has nothing above it");
        assert!(rows[2].down.is_empty(), "root has nothing below it");
    }

    #[test]
    fn merge_opens_second_lane_and_branch_point_closes_it() {
        //   m   (merge of a and b)
        //   |\
        //   a b
        //   |/
        //   base
        let (rows, width) = layout(vec![
            c("m", &["a", "b"]),
            c("a", &["base"]),
            c("b", &["base"]),
            c("base", &[]),
        ]);
        assert_eq!(width, 2);
        assert_eq!(rows[0].col, 0);
        assert!(rows[0].down.contains(&Segment { from: 0, to: 1, color: rows[0].down[1].color }));
        assert_eq!(rows[1].col, 0);
        assert_eq!(rows[2].col, 1, "second parent sits in the new lane");
        // base: both lanes converge into column 0
        assert_eq!(rows[3].col, 0);
        let into_base: Vec<_> = rows[3].up.iter().filter(|s| s.to == 0).collect();
        assert_eq!(into_base.len(), 2);
    }

    #[test]
    fn two_unrelated_tips_get_separate_lanes() {
        let (rows, width) = layout(vec![c("x2", &["x1"]), c("y1", &[]), c("x1", &[])]);
        assert_eq!(width, 2);
        assert_eq!(rows[0].col, 0);
        assert_eq!(rows[1].col, 1);
        // x lane passes through the y row
        assert!(rows[1].up.contains(&Segment { from: 0, to: 0, color: rows[0].color }));
        assert_eq!(rows[2].col, 0);
    }

    #[test]
    fn remote_head_pointer_is_not_a_branch() {
        assert!(is_remote_head("refs/remotes/origin/HEAD"));
        assert!(!is_remote_head("refs/remotes/origin/develop"));
        assert!(!is_remote_head("HEAD -> refs/heads/main"));
        assert!(!is_remote_head("refs/heads/HEAD-fix"));
    }

    #[test]
    fn parses_log_records_and_decorations() {
        let raw = format!(
            "aaa{f}bbb ccc{f}Jun{f}j@x{f}1700000000{f}HEAD -> refs/heads/main, refs/remotes/origin/main, tag: refs/tags/v1{f}Merge branch 'x'{r}\nbbb{f}{f}Jun{f}j@x{f}1600000000{f}{f}init{r}\n",
            f = FIELD,
            r = RECORD
        );
        let commits = parse_log(&raw);
        assert_eq!(commits.len(), 2);
        assert_eq!(commits[0].parents, vec!["bbb", "ccc"]);
        assert_eq!(commits[0].refs.len(), 3);
        assert_eq!(shorten_ref(&commits[0].refs[0]), "HEAD -> main");
        assert_eq!(shorten_ref(&commits[0].refs[1]), "origin/main");
        assert_eq!(shorten_ref(&commits[0].refs[2]), "tag: v1");
        assert!(commits[1].parents.is_empty());
        assert_eq!(commits[1].subject, "init");
    }
}
