//! When a branch and its remote copy have gone separate ways: what each side
//! has, pulling by merge or rebase, and a force push that can only replace
//! what the user was shown.

use crate::git::{self, GitError, GitResult};
use crate::repo::{branch_remote, current_branch};
use serde::Serialize;

/// Commits listed per side; the counts are always complete.
const LISTED: usize = 100;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SideCommit {
    pub sha: String,
    pub author: String,
    pub time: i64,
    pub subject: String,
    /// On the remote only, but the local branch has its rewritten version
    /// (amended, reworded, rebased): nothing is lost when it is replaced.
    pub replaced: bool,
    /// On the local branch only, but the remote has the same change under
    /// another message. A rebase skips it, and this message with it.
    pub message_lost: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Divergence {
    pub branch: String,
    pub remote: String,
    /// The branch's name on the remote.
    pub target: String,
    pub local_sha: String,
    pub remote_sha: String,
    /// Commits only the local branch has, newest first.
    pub mine: Vec<SideCommit>,
    pub mine_count: usize,
    /// Commits only the remote branch has, newest first.
    pub theirs: Vec<SideCommit>,
    pub theirs_count: usize,
    /// Tracked files have uncommitted changes.
    pub dirty: bool,
}

fn fail<T>(m: impl Into<String>) -> GitResult<T> {
    Err(GitError::Failed(m.into()))
}

fn rev(repo: &str, r: &str) -> GitResult<String> {
    Ok(git::run(repo, &["rev-parse", "--verify", "--quiet", &format!("{r}^{{commit}}")])?.trim().to_string())
}

/// (remote, branch there) that the checked-out `branch` pulls from or pushes to.
fn counterpart(repo: &str, branch: &str, push: bool) -> (String, String) {
    let remote = branch_remote(repo, push);
    let spec = format!("{branch}@{{{}}}", if push { "push" } else { "upstream" });
    let target = git::run(repo, &["rev-parse", "--symbolic-full-name", &spec])
        .ok()
        .and_then(|s| s.trim().strip_prefix(&format!("refs/remotes/{remote}/")).map(str::to_string))
        // never the upstream of a branch by another name: a feature branch that
        // tracks origin/main must not be pushed over main
        .unwrap_or_else(|| branch.to_string());
    (remote, target)
}

fn commits(repo: &str, range: &str) -> GitResult<Vec<(SideCommit, String)>> {
    let n = format!("--max-count={LISTED}");
    let raw = git::run(repo, &["log", "-z", &n, "--format=%H%x00%an%x00%ae%x00%at%x00%s", range])?;
    let fields: Vec<&str> = raw.split('\0').collect();
    Ok(fields
        .chunks_exact(5)
        .filter_map(|f| {
            let [sha, author, email, time, subject] = f else { return None };
            let c = SideCommit { sha: sha.to_string(), author: author.to_string(), time: time.parse().unwrap_or(0), subject: subject.to_string(), replaced: false, message_lost: false };
            // rewriting a commit keeps its author and the time it was written
            Some((c, format!("{email} {time}")))
        })
        .collect())
}

/// The remote's commits that were never part of the local branch, by its reflog.
/// Someone else's work is always among them, however much it looks like the user's.
fn never_here(repo: &str, branch: &str, local: &str, remote: &str) -> GitResult<Vec<String>> {
    let past = git::run(repo, &["reflog", "show", "--max-count=200", "--format=^%H", &format!("refs/heads/{branch}")]).unwrap_or_default();
    let not_local = format!("^{local}");
    let mut args = vec!["rev-list", "--ignore-missing", remote, &not_local];
    args.extend(past.lines().filter(|l| l.len() > 1));
    Ok(git::run(repo, &args)?.lines().map(str::to_string).collect())
}

/// What each side has, after asking the remote for its current state.
pub fn divergence(repo: &str, push: bool) -> GitResult<Divergence> {
    let Some(branch) = current_branch(repo) else { return fail("Check out a branch first (HEAD is detached).") };
    let (remote, target) = counterpart(repo, &branch, push);
    git::run_network(repo, &remote, &["fetch", "--", &remote])?;
    let there = format!("refs/remotes/{remote}/{target}");
    let local_sha = rev(repo, "HEAD")?;
    let Ok(remote_sha) = rev(repo, &there) else { return fail(format!("{remote} has no branch {target}.")) };
    let count = |range: String| -> GitResult<usize> { Ok(git::run(repo, &["rev-list", "--count", &range])?.trim().parse().unwrap_or(0)) };
    let mine_count = count(format!("{remote_sha}..{local_sha}"))?;
    let theirs_count = count(format!("{local_sha}..{remote_sha}"))?;
    let mut mine = commits(repo, &format!("{remote_sha}..{local_sha}"))?;
    let mut theirs = commits(repo, &format!("{local_sha}..{remote_sha}"))?;
    // the same change under another commit id, too
    let same_on = |side: &str| -> GitResult<Vec<String>> {
        if mine_count > LISTED || theirs_count > LISTED {
            return Ok(vec![]);
        }
        let raw = git::run(repo, &["rev-list", side, "--cherry-mark", &format!("{local_sha}...{remote_sha}")])?;
        Ok(raw.lines().filter_map(|l| l.strip_prefix('=').map(str::to_string)).collect())
    };
    let same = same_on("--right-only")?;
    let message = |sha: &str| git::run(repo, &["log", "-1", "--format=%B", sha]);
    let there_already = same.iter().map(|s| message(s)).collect::<GitResult<Vec<_>>>()?;
    for sha in same_on("--left-only")? {
        if !there_already.contains(&message(&sha)?) {
            mine.iter_mut().filter(|(c, _)| c.sha == sha).for_each(|(c, _)| c.message_lost = true);
        }
    }
    let unseen = never_here(repo, &branch, &local_sha, &remote_sha)?;
    for (c, key) in &mut theirs {
        c.replaced = same.contains(&c.sha) || (!unseen.contains(&c.sha) && mine.iter().any(|(_, k)| k == key));
    }
    let dirty = !git::run_looking(repo, "status", &["--porcelain", "--untracked-files=no"])?.trim().is_empty();
    let list = |v: Vec<(SideCommit, String)>| v.into_iter().map(|(c, _)| c).collect();
    Ok(Divergence { branch, remote, target, local_sha, remote_sha, mine: list(mine), mine_count, theirs: list(theirs), theirs_count, dirty })
}

/// Pull by "merge" or "rebase", whatever git is set to do. `remember` makes it
/// this repo's setting (pull.rebase), which a terminal follows as well.
pub fn pull_with(repo: &str, how: &str, remember: bool) -> GitResult<String> {
    let (value, args): (&str, &[&str]) = match how {
        "merge" => ("false", &["pull", "--no-rebase", "--ff", "--no-edit"]),
        // uncommitted changes are put aside and brought back
        "rebase" => ("true", &["pull", "--rebase", "--autostash"]),
        _ => return fail(format!("unknown way to pull '{how}'")),
    };
    if remember {
        git::run(repo, &["config", "--local", "pull.rebase", value])?;
    }
    git::run_network(repo, &branch_remote(repo, false), args)
}

/// Replace the remote branch with the local one, but only if both are still
/// exactly what the user saw: `local` here, `expected` on the remote.
pub fn force_push(repo: &str, branch: &str, local: &str, target: &str, expected: &str) -> GitResult<String> {
    if [local, expected].iter().any(|s| s.len() < 40 || !s.chars().all(|c| c.is_ascii_hexdigit())) {
        return fail("A force push needs the exact commits it replaces.");
    }
    if current_branch(repo).as_deref() != Some(branch) || rev(repo, "HEAD")? != local {
        return fail(format!("{branch} changed meanwhile. Nothing was pushed; look at it again first."));
    }
    let (remote, now) = counterpart(repo, branch, true);
    if now != target {
        return fail(format!("{branch} now pushes to {remote}/{now}. Nothing was pushed."));
    }
    let lease = format!("--force-with-lease=refs/heads/{target}:{expected}");
    git::run_network(repo, &remote, &["push", &lease, "--", &remote, &format!("{local}:refs/heads/{target}")]).map_err(|e| {
        if e.to_string().contains("stale info") {
            GitError::Failed(format!("Someone pushed to {remote}/{target} meanwhile. Nothing was overwritten; look at the new commits first."))
        } else {
            e
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    struct World(PathBuf);
    impl World {
        /// hub.git with one commit, cloned by "me" and "peer".
        fn new() -> World {
            let w = World(crate::profiles::testutil::home());
            std::fs::create_dir_all(w.0.join("me")).unwrap();
            w.g("me", &["init", "-q", "-b", "main"]);
            w.commit("me", "base.txt", "base");
            w.g(".", &["clone", "-q", "--bare", "me", "hub.git"]);
            let hub = w.0.join("hub.git").to_string_lossy().to_string();
            w.g("me", &["remote", "add", "origin", &hub]);
            w.g("me", &["push", "-qu", "origin", "main"]);
            w.g(".", &["clone", "-q", "hub.git", "peer"]);
            for d in ["me", "peer"] {
                for (k, v) in [("user.name", d), ("user.email", "t@x"), ("commit.gpgsign", "false"), ("core.autocrlf", "false")] {
                    w.g(d, &["config", k, v]);
                }
            }
            w
        }
        fn g(&self, d: &str, a: &[&str]) -> String {
            let o = std::process::Command::new("git")
                .arg("-C")
                .arg(self.0.join(d))
                .args(["-c", "user.name=T", "-c", "user.email=t@x", "-c", "commit.gpgsign=false"])
                .args(a)
                .output()
                .unwrap();
            assert!(o.status.success(), "git {a:?}: {}", String::from_utf8_lossy(&o.stderr));
            String::from_utf8_lossy(&o.stdout).trim().to_string()
        }
        fn commit(&self, d: &str, file: &str, msg: &str) {
            std::fs::write(self.0.join(d).join(file), msg).unwrap();
            self.g(d, &["add", "."]);
            self.g(d, &["commit", "-qm", msg]);
        }
        fn me(&self) -> String {
            self.0.join("me").to_string_lossy().to_string()
        }
        fn hub(&self) -> String {
            self.g("hub.git", &["log", "--format=%s", "main"]).replace('\n', ",")
        }
    }
    fn push_shown(w: &World, d: &Divergence) -> GitResult<String> {
        force_push(&w.me(), &d.branch, &d.local_sha, &d.target, &d.remote_sha)
    }

    #[test]
    fn an_amended_commit_replaces_its_old_version() {
        let w = World::new();
        w.commit("me", "a.txt", "one");
        w.g("me", &["push", "-q"]);
        w.g("me", &["commit", "-q", "--amend", "-m", "one, better"]);
        let d = divergence(&w.me(), true).unwrap();
        assert_eq!((d.remote.as_str(), d.target.as_str(), d.mine_count, d.theirs_count), ("origin", "main", 1, 1));
        assert!(d.theirs[0].replaced && !d.dirty);
        push_shown(&w, &d).unwrap();
        assert_eq!(w.hub(), "one, better,base");
    }

    #[test]
    fn a_rebase_that_would_drop_a_new_message_is_announced() {
        let w = World::new();
        w.commit("me", "a.txt", "one");
        w.commit("me", "b.txt", "two");
        w.g("me", &["push", "-q"]);
        // the same changes: the first with a new message, the second only rebuilt on top of it
        w.g("me", &["reset", "-q", "--hard", "HEAD~2"]);
        w.commit("me", "c.txt", "new work");
        w.g("me", &["cherry-pick", "origin/main~1"]);
        w.g("me", &["commit", "-q", "--amend", "-m", "one, better"]);
        w.g("me", &["cherry-pick", "origin/main"]);
        let d = divergence(&w.me(), true).unwrap();
        let lost: Vec<_> = d.mine.iter().map(|c| (c.subject.as_str(), c.message_lost)).collect();
        assert_eq!(lost, vec![("two", false), ("one, better", true), ("new work", false)]);
        assert!(d.theirs.iter().all(|c| c.replaced && !c.message_lost));
        // and that is what git does
        pull_with(&w.me(), "rebase", false).unwrap();
        assert_eq!(w.g("me", &["log", "--format=%s"]).replace('\n', ","), "new work,two,one,base");
    }

    #[test]
    fn someone_elses_commit_is_shown_and_never_overwritten_unseen() {
        let w = World::new();
        w.commit("me", "a.txt", "mine");
        let before = divergence(&w.me(), true).unwrap();
        assert_eq!(before.theirs_count, 0);
        w.commit("peer", "p.txt", "theirs");
        w.g("peer", &["push", "-q"]);
        let e = push_shown(&w, &before).unwrap_err().to_string();
        assert!(e.contains("meanwhile"), "{e}");
        assert_eq!(w.hub(), "theirs,base");
        // a fetch in between must not turn that into permission
        w.g("me", &["fetch", "-q"]);
        assert!(push_shown(&w, &before).is_err());
        let d = divergence(&w.me(), true).unwrap();
        assert_eq!((d.theirs[0].subject.as_str(), d.theirs[0].replaced), ("theirs", false));
        // the local branch moved after it was shown
        w.commit("me", "b.txt", "more");
        assert!(push_shown(&w, &d).unwrap_err().to_string().contains("Nothing was pushed"));
        assert_eq!(w.hub(), "theirs,base");
        push_shown(&w, &divergence(&w.me(), true).unwrap()).unwrap();
        assert_eq!(w.hub(), "more,mine,base", "after seeing it, the user may");
    }

    #[test]
    fn a_branch_that_tracks_main_is_never_pushed_over_main() {
        let w = World::new();
        w.g("me", &["switch", "-qc", "feature", "--track", "origin/main"]);
        w.commit("me", "f.txt", "feature");
        assert_eq!(counterpart(&w.me(), "feature", false), ("origin".into(), "main".into()));
        assert_eq!(counterpart(&w.me(), "feature", true), ("origin".into(), "feature".into()));
        assert!(divergence(&w.me(), true).unwrap_err().to_string().contains("no branch feature"));
        let (l, r) = (w.g("me", &["rev-parse", "HEAD"]), w.g("me", &["rev-parse", "origin/main"]));
        assert!(force_push(&w.me(), "feature", &l, "main", &r).is_err());
        assert!(force_push(&w.me(), "feature", &l, "feature", "").is_err(), "no lease, no push");
    }

    #[test]
    fn pulling_a_diverged_branch_by_merge_or_rebase() {
        for (how, want) in [("merge", 3), ("rebase", 2)] {
            let w = World::new();
            for k in ["pull.rebase", "pull.ff"] {
                let _ = git::run(&w.me(), &["config", "--unset", k]);
            }
            w.commit("me", "a.txt", "mine");
            w.commit("peer", "p.txt", "theirs");
            w.g("peer", &["push", "-q"]);
            std::fs::write(w.0.join("me/base.txt"), "unsaved").unwrap();
            assert!(divergence(&w.me(), false).unwrap().dirty);
            pull_with(&w.me(), how, how == "rebase").unwrap();
            let ahead: usize = w.g("me", &["rev-list", "--count", "HEAD", "^HEAD~1"]).parse().unwrap();
            assert!(ahead >= 1);
            let total: usize = w.g("me", &["rev-list", "--count", "HEAD"]).parse().unwrap();
            assert_eq!(total, want + 1, "{how}");
            assert_eq!(std::fs::read_to_string(w.0.join("me/base.txt")).unwrap(), "unsaved");
            let kept = git::run(&w.me(), &["config", "--local", "--get", "pull.rebase"]).map(|s| s.trim().to_string()).ok();
            assert_eq!(kept.as_deref(), (how == "rebase").then_some("true"));
        }
        assert!(pull_with("/", "squash", false).is_err());
    }

    /// The page recognises these two situations by git's words.
    #[test]
    fn git_still_says_what_the_page_looks_for() {
        let w = World::new();
        w.commit("me", "a.txt", "mine");
        w.commit("peer", "p.txt", "theirs");
        w.g("peer", &["push", "-q"]);
        let e = crate::repo::push(&w.me()).unwrap_err().to_string();
        assert!(e.contains("[rejected]"), "{e}");
        // nothing set here; on Windows git itself comes set to merge, which must not decide
        let e = crate::repo::pull(&w.me()).unwrap_err().to_string().to_lowercase();
        assert!(e.contains("not possible to fast-forward"), "{e}");
        assert_eq!(w.g("me", &["log", "-1", "--format=%s"]), "mine", "nothing was merged");
        w.g("me", &["config", "pull.ff", "only"]);
        let e = crate::repo::pull(&w.me()).unwrap_err().to_string().to_lowercase();
        assert!(e.contains("not possible to fast-forward") || e.contains("divergent branches"), "{e}");
    }
}
