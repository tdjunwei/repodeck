//! Stashes and worktrees.

use crate::git::{self, GitError, GitResult};
use serde::Serialize;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Stash {
    /// stash@{n}
    pub name: String,
    pub sha: String,
    pub time: i64,
    pub message: String,
}

pub fn parse_stashes(raw: &str) -> Vec<Stash> {
    raw.lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split('\0').collect();
            if f.len() < 4 {
                return None;
            }
            // "On main: my message" for a named stash; "WIP on main: …" stays as git wrote it
            let msg = match f[3].strip_prefix("On ") {
                Some(rest) => rest.split_once(": ").map(|(_, m)| m).unwrap_or(rest),
                None => f[3],
            };
            Some(Stash { name: f[0].into(), sha: f[1].into(), time: f[2].parse().unwrap_or(0), message: msg.into() })
        })
        .collect()
}

pub fn list(repo: &str) -> GitResult<Vec<Stash>> {
    Ok(parse_stashes(&git::run(repo, &["stash", "list", "--format=%gd%x00%H%x00%ct%x00%gs"])?))
}

/// Stash the working tree (and new files when `untracked`).
pub fn push(repo: &str, message: &str, untracked: bool) -> GitResult<String> {
    let mut args = vec!["stash", "push"];
    if untracked {
        args.push("--include-untracked");
    }
    if !message.trim().is_empty() {
        args.extend(["-m", message.trim()]);
    }
    git::run_verbose(repo, &args)
}

/// Restore the staged state too (--index); only when git says that can't be
/// done does it try again without. Any other failure (a conflict, unsaved
/// changes in the way) is reported as it is: a second try would pile onto it.
fn with_index_or_not(repo: &str, verb: &str, r: &str) -> GitResult<String> {
    match git::run_verbose(repo, &["stash", verb, "--index", r]) {
        Err(e) if e.to_string().contains("without --index") => git::run_verbose(repo, &["stash", verb, r]),
        other => other.map_err(|e| {
            let t = e.to_string();
            // git prints CONFLICT on stdout; what it left behind is the reliable sign
            let unmerged = git::run(repo, &["diff", "--name-only", "--diff-filter=U"]).unwrap_or_default();
            if !unmerged.trim().is_empty() {
                GitError::Failed(format!(
                    "The stash conflicts with the current files. It was applied with conflict markers and kept; resolve the conflicts, then delete the stash.\n\n{t}"
                ))
            } else {
                e
            }
        }),
    }
}

/// Where the stash with this commit is now. Numbers shift whenever anyone (a
/// terminal, an agent in another worktree) stashes, so they are looked up at
/// the last moment and never taken from the page.
fn find(repo: &str, sha: &str) -> GitResult<String> {
    list(repo)?
        .into_iter()
        .find(|s| s.sha == sha)
        .map(|s| s.name)
        .ok_or_else(|| GitError::Failed("That stash is no longer there. Nothing was changed.".into()))
}

pub fn apply(repo: &str, sha: &str) -> GitResult<String> {
    with_index_or_not(repo, "apply", &find(repo, sha)?)
}

pub fn pop(repo: &str, sha: &str) -> GitResult<String> {
    with_index_or_not(repo, "pop", &find(repo, sha)?)
}

pub fn drop_stash(repo: &str, sha: &str) -> GitResult<String> {
    git::run_verbose(repo, &["stash", "drop", &find(repo, sha)?])
}

// ---------------------------------------------------------------- worktrees

#[derive(Debug, Clone, Serialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub struct Worktree {
    pub path: String,
    pub head: String,
    pub branch: Option<String>,
    pub detached: bool,
    pub locked: bool,
    pub prunable: bool,
    /// The repo's main working tree.
    pub main: bool,
}

pub fn parse_worktrees(raw: &str) -> Vec<Worktree> {
    let mut out: Vec<Worktree> = vec![];
    for block in raw.split("\n\n") {
        let mut w = Worktree::default();
        for l in block.lines() {
            let (k, v) = l.split_once(' ').unwrap_or((l, ""));
            match k {
                "worktree" => w.path = v.to_string(),
                "HEAD" => w.head = v.to_string(),
                "branch" => w.branch = Some(v.strip_prefix("refs/heads/").unwrap_or(v).to_string()),
                "detached" => w.detached = true,
                "locked" => w.locked = true,
                "prunable" => w.prunable = true,
                _ => {}
            }
        }
        if !w.path.is_empty() {
            w.main = out.is_empty();
            w.path = crate::platform::slash(std::path::Path::new(&w.path));
            out.push(w);
        }
    }
    out
}

pub fn worktrees(repo: &str) -> GitResult<Vec<Worktree>> {
    Ok(parse_worktrees(&git::run(repo, &["worktree", "list", "--porcelain"])?))
}

/// A new working tree at `path`: on a new branch from `base`, or on an existing `branch`.
pub fn add_worktree(repo: &str, path: &str, branch: &str, new_branch: bool, base: &str) -> GitResult<String> {
    if std::path::Path::new(path).exists() {
        return Err(GitError::Failed(format!("{path} already exists.")));
    }
    git::check_name(branch)?;
    git::check_name(base)?;
    if new_branch {
        git::run_verbose(repo, &["worktree", "add", "-b", branch, path, base])
    } else {
        git::run_verbose(repo, &["worktree", "add", path, branch])
    }
}

/// Remove a working tree; without `force` git refuses when it has uncommitted work.
pub fn remove_worktree(repo: &str, path: &str, force: bool) -> GitResult<String> {
    // git looks for changes in it first, with a config that only that worktree has
    if let Err(e @ GitError::Untrusted(_)) = crate::trust::act(path) {
        return Err(e);
    }
    let mut args = vec!["worktree", "remove"];
    if force {
        args.push("--force");
    }
    args.push(path);
    git::run_verbose(repo, &args)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    fn repo() -> String {
        let d = crate::profiles::testutil::home().join("r");
        std::fs::create_dir_all(&d).unwrap();
        let r = d.to_string_lossy().to_string();
        for a in [&["init", "-q", "-b", "main"][..], &["config", "user.name", "T"], &["config", "user.email", "t@x"], &["config", "commit.gpgsign", "false"]] {
            git(&r, a);
        }
        std::fs::write(d.join("a.txt"), "1").unwrap();
        git(&r, &["add", "."]);
        git(&r, &["commit", "-qm", "one"]);
        r
    }
    fn git(r: &str, a: &[&str]) -> String {
        let o = Command::new("git").arg("-C").arg(r).args(a).output().unwrap();
        assert!(o.status.success(), "git {a:?}: {}", String::from_utf8_lossy(&o.stderr));
        String::from_utf8_lossy(&o.stdout).trim().to_string()
    }
    fn top(r: &str) -> String {
        list(r).unwrap()[0].sha.clone()
    }
    fn read(r: &str, f: &str) -> Option<String> {
        std::fs::read_to_string(std::path::Path::new(r).join(f)).ok()
    }

    #[test]
    fn parses_stash_list_lines() {
        let raw = "stash@{0}\x00abc\x001700000000\x00On main: wip login\nstash@{1}\x00def\x001690000000\x00WIP on main: 1234 one\n";
        let s = parse_stashes(raw);
        assert_eq!(s.len(), 2);
        assert_eq!((s[0].name.as_str(), s[0].message.as_str(), s[0].time), ("stash@{0}", "wip login", 1700000000));
        assert_eq!(s[1].message, "WIP on main: 1234 one");
    }

    #[test]
    fn stash_keeps_new_files_and_pop_brings_everything_back() {
        let r = repo();
        std::fs::write(std::path::Path::new(&r).join("a.txt"), "2").unwrap();
        std::fs::write(std::path::Path::new(&r).join("new.txt"), "n").unwrap();
        push(&r, "my work", true).unwrap();
        assert_eq!(read(&r, "a.txt").as_deref(), Some("1"));
        assert!(read(&r, "new.txt").is_none());
        let stashes = list(&r).unwrap();
        assert_eq!(stashes.len(), 1);
        assert_eq!(stashes[0].message, "my work");
        pop(&r, &top(&r)).unwrap();
        assert_eq!(read(&r, "a.txt").as_deref(), Some("2"));
        assert_eq!(read(&r, "new.txt").as_deref(), Some("n"));
        assert!(list(&r).unwrap().is_empty());
    }

    #[test]
    fn pop_with_a_conflict_keeps_the_stash_and_says_so() {
        let r = repo();
        std::fs::write(std::path::Path::new(&r).join("a.txt"), "stashed").unwrap();
        push(&r, "mine", false).unwrap();
        std::fs::write(std::path::Path::new(&r).join("a.txt"), "committed").unwrap();
        git(&r, &["commit", "-qam", "two"]);
        let err = pop(&r, &top(&r)).unwrap_err().to_string();
        assert!(err.to_lowercase().contains("conflict"), "{err}");
        assert_eq!(list(&r).unwrap().len(), 1, "a stash that didn't apply cleanly is kept");
        let a = read(&r, "a.txt").unwrap();
        assert!(a.contains("<<<<<<<") && a.matches("<<<<<<<").count() == 1, "applied once, not twice: {a}");
    }

    #[test]
    fn pop_onto_unsaved_changes_to_the_same_file_changes_nothing() {
        let r = repo();
        std::fs::write(std::path::Path::new(&r).join("a.txt"), "stashed").unwrap();
        push(&r, "mine", false).unwrap();
        std::fs::write(std::path::Path::new(&r).join("a.txt"), "typing").unwrap();
        assert!(pop(&r, &top(&r)).is_err());
        assert_eq!(read(&r, "a.txt").as_deref(), Some("typing"), "the unsaved work is untouched");
        assert_eq!(list(&r).unwrap().len(), 1);
    }

    #[test]
    fn a_stash_made_meanwhile_does_not_change_which_one_is_deleted() {
        let r = repo();
        let write = |s: &str| std::fs::write(std::path::Path::new(&r).join("a.txt"), s).unwrap();
        write("mine");
        push(&r, "mine", false).unwrap();
        let mine = top(&r);
        write("other");
        push(&r, "from an agent", false).unwrap();
        drop_stash(&r, &mine).unwrap();
        let left = list(&r).unwrap();
        assert_eq!((left.len(), left[0].message.as_str()), (1, "from an agent"));
        assert!(drop_stash(&r, &mine).is_err() && pop(&r, &mine).is_err(), "gone: say so, touch nothing");
        assert_eq!(list(&r).unwrap().len(), 1);
    }

    #[test]
    fn apply_keeps_the_stash_and_drop_removes_it() {
        let r = repo();
        std::fs::write(std::path::Path::new(&r).join("a.txt"), "2").unwrap();
        push(&r, "", false).unwrap();
        apply(&r, &top(&r)).unwrap();
        assert_eq!(read(&r, "a.txt").as_deref(), Some("2"));
        assert_eq!(list(&r).unwrap().len(), 1);
        drop_stash(&r, &top(&r)).unwrap();
        assert!(list(&r).unwrap().is_empty());
        assert!(push(&r, "", false).is_ok(), "nothing to stash is not an error worth a crash");
    }

    #[test]
    fn parses_worktree_porcelain() {
        let raw = "worktree /w/app\nHEAD abc\nbranch refs/heads/main\n\nworktree /w/app-fix\nHEAD def\nbranch refs/heads/fix/login\nlocked\n\nworktree /w/app-old\nHEAD 123\ndetached\nprunable gitdir file points to non-existent location\n\n";
        let w = parse_worktrees(raw);
        assert_eq!(w.len(), 3);
        assert!(w[0].main && w[0].branch.as_deref() == Some("main"));
        assert_eq!(w[1].branch.as_deref(), Some("fix/login"));
        assert!(w[1].locked && !w[1].main);
        assert!(w[2].detached && w[2].prunable && w[2].branch.is_none());
    }

    #[test]
    fn add_list_and_remove_worktrees() {
        let r = repo();
        let wt = std::path::Path::new(&r).parent().unwrap().join("r-wt-fix");
        let wtp = crate::platform::slash(&wt);
        add_worktree(&r, &wtp, "fix/login", true, "main").unwrap();
        let all = worktrees(&r).unwrap();
        assert_eq!(all.len(), 2);
        assert!(all.iter().any(|w| w.branch.as_deref() == Some("fix/login")));
        assert_eq!(read(&wtp, "a.txt").as_deref(), Some("1"));
        std::fs::write(wt.join("dirty.txt"), "x").unwrap();
        assert!(remove_worktree(&r, &wtp, false).is_err(), "uncommitted work is not thrown away silently");
        remove_worktree(&r, &wtp, true).unwrap();
        assert_eq!(worktrees(&r).unwrap().len(), 1);
    }
}
