//! Staging and committing from the WIP panel.

use crate::git::{self, GitError, GitResult};

fn with_paths<'a>(head: &[&'a str], paths: &'a [String]) -> Vec<&'a str> {
    let mut v: Vec<&str> = head.to_vec();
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

/// Take files out of the index, keeping the working tree.
pub fn unstage(repo: &str, paths: &[String]) -> GitResult<()> {
    if paths.is_empty() {
        return Ok(());
    }
    let has_head = git::succeeds(repo, &["rev-parse", "--verify", "--quiet", "HEAD"]);
    let args = if has_head {
        with_paths(&["restore", "--staged"], paths)
    } else {
        // nothing committed yet: there is no HEAD to restore from
        with_paths(&["rm", "--cached", "-r", "-q"], paths)
    };
    git::run(repo, &args).map(|_| ())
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
