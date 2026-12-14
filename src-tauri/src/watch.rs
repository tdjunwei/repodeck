//! Watches the open repo's folder so the app shows new changes within a moment,
//! without polling. One repo at a time: opening another replaces the watch.
//!
//! Events are grouped for a short while, then the page gets "repo-changed" with
//! whether only files changed (refresh the status) or refs too (reload history).

use crate::git::{self, GitError, GitResult};
use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// How long to keep collecting after the first event: editors and git write
/// several files in a burst.
const SETTLE: Duration = Duration::from_millis(120);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    /// Working tree or index: the status changed.
    Files,
    /// HEAD, branches, tags, a merge or rebase starting: the history changed too.
    Refs,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoChanged {
    pub path: String,
    pub refs: bool,
}

/// What a changed path means. `git_dirs` are the repo's git directory and, for a
/// worktree, the common one.
pub fn classify(path: &Path, git_dirs: &[PathBuf]) -> Option<Change> {
    for g in git_dirs {
        if let Ok(rel) = path.strip_prefix(g) {
            let first = rel.components().next().map(|c| c.as_os_str().to_string_lossy().to_string()).unwrap_or_default();
            let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            if name.ends_with(".lock") {
                return None;
            }
            return match first.as_str() {
                "index" => Some(Change::Files),
                "HEAD" | "refs" | "packed-refs" | "MERGE_HEAD" | "CHERRY_PICK_HEAD" | "REVERT_HEAD" | "rebase-merge"
                | "rebase-apply" | "ORIG_HEAD" | "FETCH_HEAD" => Some(Change::Refs),
                // objects, logs, hooks, config...: follow the changes above, or don't matter
                _ => None,
            };
        }
    }
    Some(Change::Files)
}

struct Active {
    path: String,
    _watcher: RecommendedWatcher,
}

#[derive(Default)]
pub struct RepoWatch(Mutex<Option<Active>>);

fn git_dirs(repo: &str) -> Vec<PathBuf> {
    let out = git::run(repo, &["rev-parse", "--absolute-git-dir", "--git-common-dir"]).unwrap_or_default();
    let mut dirs: Vec<PathBuf> = vec![];
    for l in out.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let p = Path::new(l);
        let p = if p.is_absolute() { p.to_path_buf() } else { Path::new(repo).join(p) };
        let p = std::fs::canonicalize(&p).unwrap_or(p);
        if !dirs.contains(&p) {
            dirs.push(p);
        }
    }
    dirs
}

/// Watch `repo` (and its git directories) and call `emit` after changes settle.
pub fn start(state: &RepoWatch, repo: &str, emit: impl Fn(RepoChanged) + Send + 'static) -> GitResult<()> {
    let mut slot = state.0.lock().unwrap_or_else(|e| e.into_inner());
    if slot.as_ref().is_some_and(|a| a.path == repo) {
        return Ok(());
    }
    *slot = None; // stops the previous watch
    let root = std::fs::canonicalize(repo).map_err(|e| GitError::Failed(format!("{repo}: {e}")))?;
    let dirs = git_dirs(repo);
    let (tx, rx) = mpsc::channel::<Change>();
    let classify_dirs = dirs.clone();
    let mut watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
        if let Ok(ev) = res {
            if ev.kind.is_access() {
                return;
            }
            for p in &ev.paths {
                if let Some(c) = classify(p, &classify_dirs) {
                    let _ = tx.send(c);
                }
            }
        }
    })
    .map_err(|e| GitError::Failed(format!("Watching {repo}: {e}")))?;
    watcher.watch(&root, RecursiveMode::Recursive).map_err(|e| GitError::Failed(format!("Watching {repo}: {e}")))?;
    // a worktree's git directories live elsewhere
    for d in dirs.iter().filter(|d| !d.starts_with(&root)) {
        let _ = watcher.watch(d, RecursiveMode::Recursive);
    }

    let path = repo.to_string();
    let p2 = path.clone();
    std::thread::spawn(move || {
        // ends when the watcher (and with it the sender) is dropped
        while let Ok(first) = rx.recv() {
            let mut refs = first == Change::Refs;
            let until = Instant::now() + SETTLE;
            while let Some(left) = until.checked_duration_since(Instant::now()) {
                match rx.recv_timeout(left) {
                    Ok(c) => refs |= c == Change::Refs,
                    Err(mpsc::RecvTimeoutError::Timeout) => break,
                    Err(mpsc::RecvTimeoutError::Disconnected) => return,
                }
            }
            emit(RepoChanged { path: p2.clone(), refs });
        }
    });
    *slot = Some(Active { path, _watcher: watcher });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_changed_path_means() {
        let g = vec![PathBuf::from("/w/app/.git")];
        let c = |p: &str| classify(Path::new(p), &g);
        assert_eq!(c("/w/app/src/main.rs"), Some(Change::Files));
        assert_eq!(c("/w/app/.git/index"), Some(Change::Files));
        assert_eq!(c("/w/app/.git/HEAD"), Some(Change::Refs));
        assert_eq!(c("/w/app/.git/refs/heads/main"), Some(Change::Refs));
        assert_eq!(c("/w/app/.git/index.lock"), None, "git is still writing");
        assert_eq!(c("/w/app/.git/objects/ab/cdef"), None);
        assert_eq!(c("/w/app/.git/logs/HEAD"), None);
        let wt = vec![PathBuf::from("/w/app/.git/worktrees/x"), PathBuf::from("/w/app/.git")];
        assert_eq!(classify(Path::new("/w/app/.git/worktrees/x/HEAD"), &wt), Some(Change::Refs));
    }

    #[test]
    fn a_real_change_arrives_quickly() {
        let d = crate::profiles::testutil::home().join("r");
        std::fs::create_dir_all(&d).unwrap();
        let r = d.to_string_lossy().to_string();
        assert!(std::process::Command::new("git").args(["init", "-q"]).current_dir(&d).status().unwrap().success());
        let state = RepoWatch::default();
        let (tx, rx) = mpsc::channel();
        start(&state, &r, move |c| {
            let _ = tx.send(c);
        })
        .unwrap();
        std::thread::sleep(Duration::from_millis(300)); // let the watch settle in
        let t = Instant::now();
        std::fs::write(d.join("new.txt"), "x").unwrap();
        let got = rx.recv_timeout(Duration::from_secs(3)).expect("a change event");
        assert!(!got.refs);
        assert!(t.elapsed() < Duration::from_millis(900), "took {:?}", t.elapsed());
    }
}
