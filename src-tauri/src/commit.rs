//! Staging and committing from the WIP panel.

use crate::git::{self, GitError, GitResult};

fn with_paths<'a>(head: &[&'a str], paths: &'a [String]) -> Vec<&'a str> {
    // file names are names, not patterns: "[id].ts" must never also mean "i.ts"
    let mut v: Vec<&str> = vec!["--literal-pathspecs"];
    v.extend(head);
    v.push("--");
    v.extend(paths.iter().map(String::as_str));
    v
}

/// Stage files as they are now, deletions included.
pub fn stage(repo: &str, paths: &[String]) -> GitResult<()> {
    if paths.is_empty() {
        return Ok(());
    }
    git::run(repo, &with_paths(&["add", "-A"], paths)).map(|_| ())
}

/// Those of `files` that still have conflict markers in them.
pub fn conflict_markers(repo: &str, files: &[String]) -> Vec<String> {
    let marked = |f: &String| {
        let bytes = std::fs::read(std::path::Path::new(repo).join(f)).unwrap_or_default(); // deleted: resolved by deleting
        let has = |m: &[u8]| bytes.split(|b| *b == b'\n').any(|l| l.starts_with(m));
        has(b"<<<<<<< ") && has(b">>>>>>> ")
    };
    files.iter().filter(|f| marked(f)).cloned().collect()
}

/// The old names of those `paths` that are staged renames. Undoing a rename has
/// to undo both halves, or the old file stays deleted.
fn renamed_from(repo: &str, paths: &[String]) -> GitResult<Vec<String>> {
    let raw = git::run(repo, &["diff", "--cached", "--name-status", "-z", "--find-renames", "--diff-filter=R", "HEAD"])?;
    let t: Vec<&str> = raw.split('\0').collect();
    Ok(t.chunks_exact(3).filter(|c| paths.iter().any(|p| p == c[2])).map(|c| c[1].to_string()).collect())
}

/// Take files out of the index, keeping the working tree.
pub fn unstage(repo: &str, paths: &[String]) -> GitResult<()> {
    if paths.is_empty() {
        return Ok(());
    }
    let has_head = git::succeeds(repo, &["rev-parse", "--verify", "--quiet", "HEAD"]);
    let mut all = paths.to_vec();
    if has_head {
        all.extend(renamed_from(repo, paths)?);
    }
    let args = if has_head {
        with_paths(&["restore", "--staged"], &all)
    } else {
        // nothing committed yet: there is no HEAD to restore from
        with_paths(&["rm", "--cached", "-r", "-q"], paths)
    };
    git::run(repo, &args).map(|_| ())
}

/// Throw away uncommitted changes: `tracked` files (staged or not) go back
/// to the last commit (or away, if they're new to the index); `untracked`
/// files are deleted. Can't be undone.
pub fn discard(repo: &str, tracked: &[String], untracked: &[String]) -> GitResult<()> {
    if !tracked.is_empty() {
        let has_head = git::succeeds(repo, &["rev-parse", "--verify", "--quiet", "HEAD"]);
        let old_names = if has_head { renamed_from(repo, tracked)? } else { vec![] };
        // files staged as new have nothing in HEAD to go back to: unstage, then delete
        let (in_head, new): (Vec<String>, Vec<String>) = tracked.iter().cloned().partition(|p| {
            has_head && git::succeeds(repo, &["cat-file", "-e", &format!("HEAD:{p}")])
        });
        if !in_head.is_empty() {
            git::run(repo, &with_paths(&["restore", "--source=HEAD", "--staged", "--worktree"], &in_head))?;
        }
        if !new.is_empty() {
            git::run(repo, &with_paths(&["rm", "--cached", "-r", "-q", "--ignore-unmatch"], &new))?;
            git::run(repo, &with_paths(&["clean", "-f", "-q"], &new))?;
        }
        // a renamed file comes back under its old name, unless something new sits there
        let (taken, free): (Vec<String>, Vec<String>) =
            old_names.into_iter().partition(|p| std::path::Path::new(repo).join(p).symlink_metadata().is_ok());
        if !free.is_empty() {
            git::run(repo, &with_paths(&["restore", "--source=HEAD", "--staged", "--worktree"], &free))?;
        }
        if !taken.is_empty() {
            git::run(repo, &with_paths(&["restore", "--staged"], &taken))?;
        }
    }
    if !untracked.is_empty() {
        // git clean only ever touches untracked files, and only inside the repo
        git::run(repo, &with_paths(&["clean", "-f", "-q"], untracked))?;
    }
    Ok(())
}

/// Commit what is staged (or reword / extend the last commit with `amend`).
/// git's own identity, hooks and signing apply.
pub fn commit(repo: &str, message: &str, amend: bool) -> GitResult<String> {
    if message.trim().is_empty() {
        return Err(GitError::Failed("Write a commit message first.".into()));
    }
    let mut args = vec!["commit", "-m", message];
    if amend {
        args.push("--amend");
    }
    git::run_verbose(repo, &args)
}

pub fn last_message(repo: &str) -> GitResult<String> {
    Ok(git::run(repo, &["log", "-1", "--format=%B"])?.trim_end().to_string())
}

/// Add a commit that undoes `sha` (against its first parent for a merge).
pub fn revert(repo: &str, sha: &str) -> GitResult<String> {
    let parents = git::run(repo, &["rev-list", "--parents", "-n", "1", sha])?;
    let is_merge = parents.split_whitespace().count() > 2;
    let mut args = vec!["revert", "--no-edit"];
    if is_merge {
        args.extend(["-m", "1"]);
    }
    args.push(sha);
    git::run_verbose(repo, &args)
}

/// The commit is on a remote-tracking branch (rewording it needs a force push).
pub fn is_pushed(repo: &str, sha: &str) -> bool {
    git::run(repo, &["branch", "-r", "--contains", sha]).map(|o| !o.trim().is_empty()).unwrap_or(false)
}

fn field(repo: &str, sha: &str, fmt: &str) -> GitResult<String> {
    Ok(git::run(repo, &["log", "-1", &format!("--format={fmt}"), sha])?.trim_end_matches('\n').to_string())
}

/// `git commit-tree` with the original commit's author (name, email, date).
fn recommit(repo: &str, original: &str, tree: &str, parents: &[String], message: &str) -> GitResult<String> {
    let mut args: Vec<&str> = vec!["commit-tree", tree];
    for p in parents {
        args.extend(["-p", p.as_str()]);
    }
    args.extend(["-m", message]);
    let mut cmd = git::command(repo, &args)?;
    cmd.env("GIT_AUTHOR_NAME", field(repo, original, "%an")?)
        .env("GIT_AUTHOR_EMAIL", field(repo, original, "%ae")?)
        .env("GIT_AUTHOR_DATE", field(repo, original, "%aI")?);
    let out = cmd.output()?;
    if !out.status.success() {
        return Err(GitError::Failed(String::from_utf8_lossy(&out.stderr).trim().to_string()));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RewordInfo {
    /// Commits after this one that get rebuilt.
    pub after: usize,
    pub pushed: bool,
    /// Why the message can't be changed here, if it can't.
    pub blocked: Option<String>,
}

/// What changing a commit's message would do, before the user commits to it.
pub fn reword_info(repo: &str, sha: &str) -> RewordInfo {
    let pushed = is_pushed(repo, sha);
    let head = git::run(repo, &["rev-parse", "HEAD"]).unwrap_or_default().trim().to_string();
    let target = git::run(repo, &["rev-parse", sha]).unwrap_or_default().trim().to_string();
    let blocked = |m: &str| RewordInfo { after: 0, pushed, blocked: Some(m.into()) };
    if target == head && !head.is_empty() {
        return RewordInfo { after: 0, pushed, blocked: None };
    }
    if !git::succeeds(repo, &["symbolic-ref", "-q", "HEAD"]) {
        return blocked("Check out a branch first (HEAD is detached).");
    }
    if !git::succeeds(repo, &["merge-base", "--is-ancestor", &target, "HEAD"]) {
        return blocked("Only commits on the checked-out branch can be edited.");
    }
    let lines = git::run(repo, &["rev-list", "--parents", &format!("{target}..HEAD")]).unwrap_or_default();
    if lines.lines().any(|l| l.split_whitespace().count() > 2) {
        return blocked("A merge commit comes after this one, so its message can't be changed without flattening history.");
    }
    RewordInfo { after: lines.lines().count(), pushed, blocked: None }
}

/// Change a commit's message. The last commit is amended (staged changes stay
/// staged); an older one is rewritten together with the commits after it, with
/// the same files and authors, without touching the working tree.
pub fn reword(repo: &str, sha: &str, message: &str) -> GitResult<String> {
    if message.trim().is_empty() {
        return Err(GitError::Failed("Write a commit message first.".into()));
    }
    let target = git::run(repo, &["rev-parse", "--verify", &format!("{sha}^{{commit}}")])?.trim().to_string();
    let head = git::run(repo, &["rev-parse", "HEAD"])?.trim().to_string();
    if target == head {
        // --only with no paths: change the message, leave the index out of it
        return git::run_verbose(repo, &["commit", "--amend", "--only", "-m", message]);
    }
    let branch = git::run(repo, &["symbolic-ref", "-q", "HEAD"])
        .map_err(|_| GitError::Failed("Check out a branch first (HEAD is detached).".into()))?
        .trim()
        .to_string();
    if !git::succeeds(repo, &["merge-base", "--is-ancestor", &target, "HEAD"]) {
        return Err(GitError::Failed("That commit isn't on the checked-out branch.".into()));
    }
    // HEAD back to the target, oldest last
    let chain: Vec<String> = git::run(repo, &["rev-list", "--parents", &format!("{target}..HEAD")])?
        .lines()
        .map(str::to_string)
        .collect();
    if chain.iter().any(|l| l.split_whitespace().count() > 2) {
        return Err(GitError::Failed(
            "There is a merge commit after this one, so its message can't be changed here without flattening history.".into(),
        ));
    }
    let target_parents: Vec<String> =
        git::run(repo, &["rev-list", "--parents", "-n", "1", &target])?.split_whitespace().skip(1).map(str::to_string).collect();
    let tree = git::run(repo, &["rev-parse", &format!("{target}^{{tree}}")])?.trim().to_string();
    let mut new_tip = recommit(repo, &target, &tree, &target_parents, message)?;
    for line in chain.iter().rev() {
        let c = line.split_whitespace().next().unwrap_or_default();
        let tree = git::run(repo, &["rev-parse", &format!("{c}^{{tree}}")])?.trim().to_string();
        let msg = git::run(repo, &["log", "-1", "--format=%B", c])?;
        new_tip = recommit(repo, c, &tree, &[new_tip], msg.trim_end())?;
    }
    // move the branch only if nobody moved it meanwhile
    git::run(repo, &["update-ref", "-m", "RepoDeck: reword", &branch, &new_tip, &head])?;
    Ok(new_tip)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::status::repo_status;
    use std::process::Command;

    fn repo() -> String {
        let d = crate::profiles::testutil::home().join("r");
        std::fs::create_dir_all(&d).unwrap();
        let g = |a: &[&str]| assert!(Command::new("git").arg("-C").arg(&d).args(a).status().unwrap().success());
        g(&["init", "-q", "-b", "main"]);
        g(&["config", "user.name", "T"]);
        g(&["config", "user.email", "t@x"]);
        g(&["config", "commit.gpgsign", "false"]);
        d.to_string_lossy().to_string()
    }
    fn write(r: &str, f: &str, s: &str) {
        std::fs::write(std::path::Path::new(r).join(f), s).unwrap();
    }
    fn staged(r: &str) -> Vec<String> {
        repo_status(r).files.into_iter().filter(|f| f.index != '.' && !f.untracked).map(|f| f.path).collect()
    }

    #[test]
    fn stage_and_unstage_work_before_the_first_commit() {
        let r = repo();
        write(&r, "a.txt", "a");
        write(&r, "b c.txt", "b");
        stage(&r, &["a.txt".into(), "b c.txt".into()]).unwrap();
        assert_eq!(staged(&r).len(), 2);
        unstage(&r, &["b c.txt".into()]).unwrap();
        assert_eq!(staged(&r), vec!["a.txt"]);
    }

    #[test]
    fn commit_then_amend_and_read_the_last_message() {
        let r = repo();
        write(&r, "a.txt", "a");
        stage(&r, &["a.txt".into()]).unwrap();
        assert!(commit(&r, "  ", false).is_err(), "empty message");
        commit(&r, "Add a\n\nBody line", false).unwrap();
        assert_eq!(last_message(&r).unwrap(), "Add a\n\nBody line");
        write(&r, "a.txt", "a2");
        stage(&r, &["a.txt".into()]).unwrap();
        commit(&r, "Add a (fixed)", true).unwrap();
        assert_eq!(last_message(&r).unwrap(), "Add a (fixed)");
        let n = Command::new("git").args(["-C", &r, "rev-list", "--count", "HEAD"]).output().unwrap();
        assert_eq!(String::from_utf8_lossy(&n.stdout).trim(), "1", "amend replaced the commit");
        assert!(staged(&r).is_empty());
    }

    #[test]
    fn deleted_files_stage_as_deletions_and_unstage_back() {
        let r = repo();
        write(&r, "a.txt", "a");
        stage(&r, &["a.txt".into()]).unwrap();
        commit(&r, "a", false).unwrap();
        std::fs::remove_file(std::path::Path::new(&r).join("a.txt")).unwrap();
        stage(&r, &["a.txt".into()]).unwrap();
        assert_eq!(repo_status(&r).files[0].index, 'D');
        unstage(&r, &["a.txt".into()]).unwrap();
        assert_eq!(repo_status(&r).files[0].index, '.');
    }

    fn git(r: &str, a: &[&str]) -> String {
        let o = Command::new("git").arg("-C").arg(r).args(a).output().unwrap();
        assert!(o.status.success(), "git {a:?}: {}", String::from_utf8_lossy(&o.stderr));
        String::from_utf8_lossy(&o.stdout).trim().to_string()
    }
    fn commit_file(r: &str, f: &str, s: &str, msg: &str) -> String {
        write(r, f, s);
        stage(r, &[f.into()]).unwrap();
        commit(r, msg, false).unwrap();
        git(r, &["rev-parse", "HEAD"])
    }

    #[test]
    fn revert_adds_a_commit_that_undoes_one() {
        let r = repo();
        commit_file(&r, "a.txt", "1", "one");
        let two = commit_file(&r, "a.txt", "2", "two");
        revert(&r, &two).unwrap();
        assert_eq!(std::fs::read_to_string(std::path::Path::new(&r).join("a.txt")).unwrap(), "1");
        assert!(last_message(&r).unwrap().starts_with("Revert \"two\""));
    }

    #[test]
    fn rewording_the_last_commit_leaves_staged_work_alone() {
        let r = repo();
        let one = commit_file(&r, "a.txt", "1", "one");
        write(&r, "b.txt", "b");
        stage(&r, &["b.txt".into()]).unwrap();
        reword(&r, &one, "one, reworded").unwrap();
        assert_eq!(last_message(&r).unwrap(), "one, reworded");
        assert_eq!(staged(&r), vec!["b.txt"], "staged files stay staged, not committed");
    }

    #[test]
    fn rewording_an_older_commit_keeps_contents_authors_and_later_commits() {
        let r = repo();
        commit_file(&r, "a.txt", "1", "one");
        let two = commit_file(&r, "a.txt", "2", "two");
        // a later commit by someone else, and uncommitted work in the tree
        write(&r, "b.txt", "b");
        stage(&r, &["b.txt".into()]).unwrap();
        git(&r, &["-c", "user.name=Other", "-c", "user.email=o@x", "commit", "-qm", "three"]);
        let tree_before = git(&r, &["rev-parse", "HEAD^{tree}"]);
        write(&r, "a.txt", "dirty");

        reword(&r, &two, "two, reworded\n\nwith a body").unwrap();
        let log = git(&r, &["log", "--format=%s|%an", "-3"]);
        assert_eq!(log, "three|Other\ntwo, reworded|T\none|T");
        assert_eq!(git(&r, &["rev-parse", "HEAD^{tree}"]), tree_before, "same files");
        assert_eq!(std::fs::read_to_string(std::path::Path::new(&r).join("a.txt")).unwrap(), "dirty", "working tree untouched");
        assert_eq!(git(&r, &["log", "-1", "--format=%B", "HEAD~1"]), "two, reworded\n\nwith a body");
    }

    #[test]
    fn rewording_refuses_merges_on_the_way_and_commits_not_on_this_branch() {
        let r = repo();
        let one = commit_file(&r, "a.txt", "1", "one");
        git(&r, &["switch", "-qc", "side"]);
        let side = commit_file(&r, "s.txt", "s", "side");
        git(&r, &["switch", "-q", "main"]);
        commit_file(&r, "a.txt", "2", "two");
        assert!(reword(&r, &side, "x").is_err(), "not on this branch");
        git(&r, &["-c", "commit.gpgsign=false", "merge", "-q", "--no-edit", "side"]);
        let err = reword(&r, &one, "x").unwrap_err().to_string();
        assert!(err.contains("merge"), "{err}");
    }

    #[test]
    fn reword_info_counts_the_commits_that_get_rebuilt() {
        let r = repo();
        let one = commit_file(&r, "a.txt", "1", "one");
        commit_file(&r, "a.txt", "2", "two");
        let three = commit_file(&r, "a.txt", "3", "three");
        let i = reword_info(&r, &one);
        assert_eq!((i.after, i.blocked.is_none()), (2, true));
        assert_eq!(reword_info(&r, &three).after, 0);
        git(&r, &["switch", "-q", "--detach", "HEAD"]);
        assert!(reword_info(&r, &one).blocked.is_some(), "detached");
    }

    #[test]
    fn discard_throws_away_changes_new_files_and_staged_ones() {
        let r = repo();
        commit_file(&r, "a.txt", "1", "one");
        write(&r, "a.txt", "changed");
        write(&r, "new.txt", "n");
        write(&r, "staged-new.txt", "s");
        stage(&r, &["staged-new.txt".into()]).unwrap();
        write(&r, "keep.txt", "k");
        discard(&r, &["a.txt".into(), "staged-new.txt".into()], &["new.txt".into()]).unwrap();
        let p = |f: &str| std::path::Path::new(&r).join(f);
        assert_eq!(std::fs::read_to_string(p("a.txt")).unwrap(), "1");
        assert!(!p("new.txt").exists() && !p("staged-new.txt").exists());
        assert!(p("keep.txt").exists(), "only the named files");
        assert!(staged(&r).is_empty());
    }

    #[test]
    fn brackets_and_stars_in_a_file_name_are_not_patterns() {
        let r = repo();
        let read = |f: &str| std::fs::read_to_string(std::path::Path::new(&r).join(f)).ok();
        for f in ["[id].ts", "i.ts", "d.ts"] {
            commit_file(&r, f, "1", f);
            write(&r, f, "edited");
        }
        write(&r, "[ab].txt", "new");
        write(&r, "a.txt", "precious");
        stage(&r, &["[id].ts".into()]).unwrap();
        assert_eq!(staged(&r), vec!["[id].ts"]);
        stage(&r, &["i.ts".into()]).unwrap();
        unstage(&r, &["[id].ts".into()]).unwrap();
        assert_eq!(staged(&r), vec!["i.ts"]);
        discard(&r, &["[id].ts".into()], &["[ab].txt".into()]).unwrap();
        assert_eq!(read("[id].ts").as_deref(), Some("1"));
        assert_eq!(read("i.ts").as_deref(), Some("edited"));
        assert_eq!(read("d.ts").as_deref(), Some("edited"));
        assert!(read("[ab].txt").is_none());
        assert_eq!(read("a.txt").as_deref(), Some("precious"));
        // a new folder listed as one row
        std::fs::create_dir_all(std::path::Path::new(&r).join("dir/sub")).unwrap();
        write(&r, "dir/sub/x", "x");
        discard(&r, &[], &["dir/".into()]).unwrap();
        assert!(read("dir/sub/x").is_none());
    }

    #[test]
    fn a_conflict_is_resolved_and_continued_without_a_terminal() {
        for (op, resolution) in [("merge", "both"), ("cherry-pick", "both"), ("rebase", "both"), ("merge", "ours"), ("cherry-pick", "ours"), ("rebase", "ours")] {
            let r = repo();
            commit_file(&r, "f", "base", "base");
            git(&r, &["switch", "-qc", "topic"]);
            let theirs = commit_file(&r, "f", "topic", "topic");
            git(&r, &["switch", "-q", "main"]);
            commit_file(&r, "f", "ours", "main work");
            let failed = match op {
                "merge" => crate::repo::merge(&r, "main", "topic"),
                "cherry-pick" => crate::repo::cherry_pick(&r, &theirs),
                _ => {
                    git(&r, &["switch", "-q", "topic"]);
                    crate::repo::rebase(&r, "topic", "main")
                }
            };
            assert!(failed.is_err());
            let st = repo_status(&r);
            assert_eq!((st.operation.as_deref(), st.conflicted), (Some(op), 1));
            assert_eq!(conflict_markers(&r, &["f".into()]), vec!["f"]);
            assert!(crate::repo::continue_operation(&r, op).is_err(), "not while it's unresolved");
            write(&r, "f", resolution);
            assert!(conflict_markers(&r, &["f".into()]).is_empty());
            stage(&r, &["f".into()]).unwrap();
            crate::repo::continue_operation(&r, op).unwrap_or_else(|e| panic!("{op} {resolution}: {e}"));
            let st = repo_status(&r);
            assert_eq!((st.operation, st.files.len()), (None, 0), "{op} {resolution}");
        }
    }

    #[test]
    fn a_staged_rename_is_undone_as_a_whole() {
        let r = repo();
        let read = |f: &str| std::fs::read_to_string(std::path::Path::new(&r).join(f)).ok();
        commit_file(&r, "old.txt", "hello\nworld\n", "one");
        git(&r, &["mv", "old.txt", "new.txt"]);
        unstage(&r, &["new.txt".into()]).unwrap();
        assert!(staged(&r).is_empty(), "both halves are unstaged");
        assert!(read("new.txt").is_some());
        git(&r, &["add", "-A"]);
        discard(&r, &["new.txt".into()], &[]).unwrap();
        assert!(read("old.txt").is_some_and(|s| s.starts_with("hello")));
        assert!(read("new.txt").is_none());
        assert!(repo_status(&r).files.is_empty());
        // a new file that took the old name is not overwritten
        git(&r, &["mv", "old.txt", "new.txt"]);
        write(&r, "old.txt", "something new");
        discard(&r, &["new.txt".into()], &[]).unwrap();
        assert_eq!(read("old.txt").as_deref(), Some("something new"));
    }

    #[test]
    fn pushed_commits_are_reported() {
        let r = repo();
        let one = commit_file(&r, "a.txt", "1", "one");
        assert!(!is_pushed(&r, &one));
        git(&r, &["update-ref", "refs/remotes/origin/main", &one]);
        assert!(is_pushed(&r, &one));
    }

    #[test]
    fn nothing_staged_cannot_commit_but_can_amend_the_message() {
        let r = repo();
        write(&r, "a.txt", "a");
        stage(&r, &["a.txt".into()]).unwrap();
        commit(&r, "a", false).unwrap();
        assert!(commit(&r, "b", false).is_err());
        commit(&r, "renamed message", true).unwrap();
        assert_eq!(last_message(&r).unwrap(), "renamed message");
    }
}
