//! One file through time: the commits that changed it, and who wrote each line.
//! Both read commits only, never the working tree: comparing that would start
//! the repo's own filters.

use serde::Serialize;

use crate::git::{self, GitError, GitResult};

const MAX_BLAME_BYTES: usize = 12 << 20;
const MAX_BLAME_LINES: usize = 10_000;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FileCommit {
    pub sha: String,
    pub author: String,
    pub email: String,
    pub time: i64,
    pub subject: String,
    pub status: String,
    /// What the file was called in that commit, and before it when it was renamed there.
    pub path: String,
    pub orig: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileHistory {
    pub commits: Vec<FileCommit>,
    pub truncated: bool,
}

/// The commits up to `rev` that changed `path`, newest first, also under its earlier names.
pub fn history(repo: &str, rev: &str, path: &str, limit: usize) -> GitResult<FileHistory> {
    git::check_name(rev)?;
    let n = format!("-n{}", limit + 1);
    let args = ["-M", "--follow", "--name-status", "-z", &n, "--format=%H%x00%an%x00%ae%x00%at%x00%s", rev, "--", path];
    let mut commits = parse_history(&git::run_looking(repo, "log", &args)?, path);
    let truncated = commits.len() > limit;
    commits.truncate(limit);
    Ok(FileHistory { commits, truncated })
}

fn parse_history(raw: &str, path: &str) -> Vec<FileCommit> {
    let mut out = Vec::new();
    let mut now = path.to_string();
    let mut t = raw.split('\0').peekable();
    loop {
        while t.next_if(|s| s.is_empty()).is_some() {}
        let (Some(sha), Some(author), Some(email), Some(time), Some(subject)) = (t.next(), t.next(), t.next(), t.next(), t.next()) else {
            return out;
        };
        let mut c = FileCommit {
            sha: sha.trim().into(),
            author: author.into(),
            email: email.into(),
            time: time.parse().unwrap_or(0),
            subject: subject.into(),
            status: "M".into(),
            path: now.clone(),
            orig: None,
        };
        // the change itself follows on a line of its own
        if let Some(status) = t.next_if(|s| s.starts_with('\n')) {
            c.status = status.trim().chars().take(1).collect();
            if matches!(c.status.as_str(), "R" | "C") {
                c.orig = t.next().map(str::to_string);
            }
            if let Some(p) = t.next() {
                c.path = p.to_string();
            }
        }
        now = c.orig.clone().unwrap_or_else(|| c.path.clone());
        out.push(c);
    }
}

/// Lines next to each other that came with the same commit.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BlameBlock {
    pub sha: String,
    pub author: String,
    pub email: String,
    pub time: i64,
    pub subject: String,
    /// Number of the first line.
    pub start: usize,
    pub lines: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Blame {
    pub blocks: Vec<BlameBlock>,
    pub binary: bool,
    pub truncated: bool,
}

pub fn blame(repo: &str, rev: &str, path: &str) -> GitResult<Blame> {
    git::check_name(rev)?;
    // blame.ignoreRevsFile names a file that many repos don't have, and git then refuses;
    // one that never ends would hold it up. Only this option keeps git from opening it.
    let args = ["--no-ignore-revs-file", "--porcelain", rev, "--", path];
    let raw = git::run_looking_up_to(repo, "blame", &args, MAX_BLAME_BYTES)?;
    if raw.contains('\0') {
        return Ok(Blame { blocks: vec![], binary: true, truncated: false });
    }
    let (blocks, all) = parse_blame(&raw);
    Ok(Blame { blocks, binary: false, truncated: !all || raw.len() > MAX_BLAME_BYTES })
}

/// The blocks, and whether every line is in them.
fn parse_blame(raw: &str) -> (Vec<BlameBlock>, bool) {
    // git describes a commit only the first time it comes up
    let mut known: std::collections::HashMap<String, BlameBlock> = Default::default();
    let mut blocks: Vec<BlameBlock> = Vec::new();
    let mut count = 0;
    let mut sha = String::new();
    for line in raw.split('\n') {
        if let Some(text) = line.strip_prefix('\t') {
            if count == MAX_BLAME_LINES {
                return (blocks, false);
            }
            count += 1;
            let text = text.strip_suffix('\r').unwrap_or(text).to_string();
            match blocks.last_mut() {
                Some(b) if b.sha == sha => b.lines.push(text),
                _ => {
                    let Some(k) = known.get(&sha) else { continue };
                    blocks.push(BlameBlock { start: count, lines: vec![text], ..k.clone() });
                }
            }
            sha.clear();
            continue;
        }
        let (key, value) = line.split_once(' ').unwrap_or((line, ""));
        if sha.is_empty() {
            sha = key.to_string();
            known.entry(sha.clone()).or_insert_with(|| BlameBlock {
                sha: key.into(),
                author: String::new(),
                email: String::new(),
                time: 0,
                subject: String::new(),
                start: 0,
                lines: vec![],
            });
        } else if let Some(k) = known.get_mut(&sha) {
            match key {
                "author" => k.author = value.into(),
                "author-mail" => k.email = value.trim_matches(['<', '>']).into(),
                "author-time" => k.time = value.parse().unwrap_or(0),
                "summary" => k.subject = value.into(),
                _ => {}
            }
        }
    }
    (blocks, true)
}

/// What the user reads when the file isn't in that commit.
pub fn plain(e: GitError, path: &str) -> GitError {
    match e {
        GitError::Failed(m) if m.contains("no such path") => GitError::Failed(format!("{path} isn't in this commit.")),
        e => e,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo() -> (String, impl Fn(&[&str]) -> String) {
        let d = crate::profiles::testutil::home().join("r");
        std::fs::create_dir_all(&d).unwrap();
        let dir = d.clone();
        let g = move |a: &[&str]| {
            let o = std::process::Command::new("git").arg("-C").arg(&dir).args(a).output().unwrap();
            assert!(o.status.success(), "git {a:?}: {}", String::from_utf8_lossy(&o.stderr));
            String::from_utf8_lossy(&o.stdout).trim().to_string()
        };
        g(&["init", "-q", "-b", "main"]);
        for (k, v) in [("user.name", "Ann Lee"), ("user.email", "a@x"), ("commit.gpgsign", "false"), ("core.autocrlf", "false")] {
            g(&["config", k, v]);
        }
        (d.to_string_lossy().to_string(), g)
    }

    #[test]
    fn history_follows_a_rename_and_leaves_other_files_out() {
        let (r, g) = repo();
        let d = std::path::PathBuf::from(&r);
        let old = "旧 name.txt";
        std::fs::write(d.join(old), "1\n2\n3\n4\n5\n").unwrap();
        g(&["add", "."]);
        g(&["commit", "-qm", "one"]);
        g(&["mv", old, "b.txt"]);
        g(&["commit", "-q", "--allow-empty-message", "-m", ""]);
        std::fs::write(d.join("other"), "x").unwrap();
        g(&["add", "."]);
        g(&["commit", "-qm", "other"]);
        std::fs::write(d.join("b.txt"), "1\n2\n3\n4\n5\n6\n").unwrap();
        g(&["commit", "-qam", "more"]);

        let h = history(&r, "HEAD", "b.txt", 10).unwrap();
        assert!(!h.truncated);
        let seen: Vec<_> = h.commits.iter().map(|c| (c.subject.as_str(), c.status.as_str(), c.path.as_str(), c.orig.as_deref())).collect();
        assert_eq!(seen, [("more", "M", "b.txt", None), ("", "R", "b.txt", Some(old)), ("one", "A", old, None)]);
        assert_eq!((h.commits[0].author.as_str(), h.commits[0].email.as_str()), ("Ann Lee", "a@x"));

        let h = history(&r, "HEAD", "b.txt", 2).unwrap();
        assert!(h.truncated && h.commits.len() == 2);
        assert!(history(&r, "--output=x", "b.txt", 2).is_err());
        // each diff can be asked for with what the history says
        let c = &history(&r, "HEAD", "b.txt", 10).unwrap().commits[1];
        assert!(crate::repo::commit_file_diff(&r, &c.sha, &c.path, c.orig.as_deref()).unwrap().contains("rename from"));
    }

    #[test]
    fn blame_names_the_commit_of_each_line() {
        let (r, g) = repo();
        let f = std::path::PathBuf::from(&r).join("a.txt");
        std::fs::write(&f, "one\n\ttab\nthree\n").unwrap();
        g(&["add", "."]);
        g(&["commit", "-qm", "first"]);
        let first = g(&["rev-parse", "HEAD"]);
        std::fs::write(&f, "one\nTWO\r\nthree\n").unwrap();
        g(&["commit", "-qam", "second"]);
        std::fs::write(&f, "not committed\n").unwrap();

        let b = blame(&r, "HEAD", "a.txt").unwrap();
        assert!(!b.binary && !b.truncated);
        let seen: Vec<_> = b.blocks.iter().map(|b| (b.start, b.subject.as_str(), b.lines.join("|"))).collect();
        assert_eq!(seen, [(1, "first", "one".into()), (2, "second", "TWO".into()), (3, "first", "three".to_string())]);
        assert_eq!((b.blocks[2].author.as_str(), b.blocks[2].email.as_str()), ("Ann Lee", "a@x"));
        assert_eq!(blame(&r, &first, "a.txt").unwrap().blocks[0].lines, ["one", "\ttab", "three"]);

        let e = blame(&r, "HEAD", "gone.txt").map_err(|e| plain(e, "gone.txt")).unwrap_err();
        assert!(e.to_string().starts_with("gone.txt isn't in this commit."), "{e}");
    }

    #[test]
    fn blame_works_when_the_list_of_commits_to_skip_is_missing() {
        let (r, g) = repo();
        std::fs::write(std::path::PathBuf::from(&r).join("a.txt"), "one\n").unwrap();
        g(&["add", "."]);
        g(&["commit", "-qm", "first"]);
        g(&["config", "blame.ignoreRevsFile", ".git-blame-ignore-revs"]);
        assert_eq!(blame(&r, "HEAD", "a.txt").unwrap().blocks[0].lines, ["one"]);
    }

    #[test]
    fn blame_of_binary_and_very_long_files() {
        let (r, g) = repo();
        let d = std::path::PathBuf::from(&r);
        std::fs::write(d.join("bin"), b"a\0b\n").unwrap();
        std::fs::write(d.join("empty"), "").unwrap();
        std::fs::write(d.join("long"), "x\n".repeat(MAX_BLAME_LINES + 1)).unwrap();
        g(&["add", "."]);
        g(&["commit", "-qm", "first"]);
        assert!(blame(&r, "HEAD", "bin").unwrap().binary);
        let b = blame(&r, "HEAD", "empty").unwrap();
        assert!(b.blocks.is_empty() && !b.truncated);
        let b = blame(&r, "HEAD", "long").unwrap();
        assert!(b.truncated);
        assert_eq!(b.blocks[0].lines.len(), MAX_BLAME_LINES);
    }
}
