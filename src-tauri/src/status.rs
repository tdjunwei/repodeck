//! Working-tree status for one repo, parsed from
//! `git status --porcelain=v2 --branch -z`.

use serde::Serialize;
use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;

use crate::git::{self, GitResult};

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FileChange {
    pub path: String,
    /// Original path for renames/copies.
    pub orig: Option<String>,
    /// Status letter in the index (staged side); '.' when unchanged.
    pub index: char,
    /// Status letter in the working tree; '.' when unchanged.
    pub worktree: char,
    pub conflicted: bool,
    pub untracked: bool,
}

#[derive(Debug, Clone, Serialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BranchInfo {
    /// None when HEAD is detached or the repo has no commits yet.
    pub head: Option<String>,
    pub oid: Option<String>,
    pub upstream: Option<String>,
    pub ahead: u32,
    pub behind: u32,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RepoStatus {
    pub path: String,
    pub name: String,
    pub branch: BranchInfo,
    pub staged: u32,
    pub unstaged: u32,
    pub untracked: u32,
    pub conflicted: u32,
    /// "merge", "rebase", "cherry-pick", "revert" while one is in progress.
    pub operation: Option<String>,
    pub last_commit_time: Option<i64>,
    pub files: Vec<FileChange>,
    pub error: Option<String>,
    /// Absolute path of the config file that set user.email (the repo's profile).
    pub profile: Option<String>,
}

/// Parse the NUL-separated output of `git status --porcelain=v2 --branch -z`.
pub fn parse_porcelain_v2(raw: &str) -> (BranchInfo, Vec<FileChange>) {
    let mut branch = BranchInfo::default();
    let mut files = Vec::new();
    let mut tokens = raw.split('\0').filter(|t| !t.is_empty());

    while let Some(entry) = tokens.next() {
        if let Some(rest) = entry.strip_prefix("# ") {
            let (key, value) = rest.split_once(' ').unwrap_or((rest, ""));
            match key {
                "branch.oid" if value != "(initial)" => branch.oid = Some(value.to_string()),
                "branch.head" if value != "(detached)" => branch.head = Some(value.to_string()),
                "branch.upstream" => branch.upstream = Some(value.to_string()),
                "branch.ab" => {
                    for part in value.split_whitespace() {
                        if let Some(n) = part.strip_prefix('+') {
                            branch.ahead = n.parse().unwrap_or(0);
                        } else if let Some(n) = part.strip_prefix('-') {
                            branch.behind = n.parse().unwrap_or(0);
                        }
                    }
                }
                _ => {}
            }
            continue;
        }

        let kind = entry.chars().next().unwrap_or(' ');
        match kind {
            '1' => {
                let f: Vec<&str> = entry.splitn(9, ' ').collect();
                if f.len() == 9 {
                    files.push(change(f[1], f[8], None, false));
                }
            }
            '2' => {
                let f: Vec<&str> = entry.splitn(10, ' ').collect();
                if f.len() == 10 {
                    let orig = tokens.next().map(str::to_string);
                    files.push(change(f[1], f[9], orig, false));
                }
            }
            'u' => {
                let f: Vec<&str> = entry.splitn(11, ' ').collect();
                if f.len() == 11 {
                    files.push(change(f[1], f[10], None, true));
                }
            }
            '?' => files.push(FileChange {
                path: entry[2..].to_string(),
                orig: None,
                index: '.',
                worktree: '?',
                conflicted: false,
                untracked: true,
            }),
            _ => {} // '!' ignored files and anything unknown
        }
    }
    (branch, files)
}

fn change(xy: &str, path: &str, orig: Option<String>, conflicted: bool) -> FileChange {
    let mut c = xy.chars();
    FileChange {
        path: path.to_string(),
        orig,
        index: c.next().unwrap_or('.'),
        worktree: c.next().unwrap_or('.'),
        conflicted,
        untracked: false,
    }
}

/// Which config file supplies user.email here.
pub(crate) fn profile_origin(repo: &str) -> Option<String> {
    crate::trust::known(repo).ok()?.email_from
}

/// The profile whose accounts this repo uses: where user.email comes from in
/// the global config and its includeIf files, ignoring a repo-local identity
/// (that only changes the commit author, not the folder's profile).
pub(crate) fn account_profile(repo: &str) -> Option<String> {
    let home = crate::platform::home_dir();
    account_profile_with(repo, &crate::profiles::global_config_path(&home))
}

pub(crate) fn account_profile_with(repo: &str, global: &Path) -> Option<String> {
    crate::trust::view(repo).ok()?;
    let mut cmd = std::process::Command::new(crate::platform::tool("git"));
    crate::platform::quiet(&mut cmd);
    let out = cmd
        .env("GIT_CONFIG_GLOBAL", global)
        .args(["-C", repo, "config", "--global", "--includes", "-z", "--show-origin", "--get", "user.email"])
        .output()
        .ok()
        .filter(|o| o.status.success())?;
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    let origin = text.split('\0').next()?.strip_prefix("file:")?.to_string();
    let path = Path::new(&origin);
    let abs = if path.is_absolute() { path.to_path_buf() } else { Path::new(repo).join(path) };
    Some(crate::platform::slash(&abs))
}

fn operation_in_progress(repo: &str) -> Option<String> {
    let dir = crate::trust::known(repo).ok()?.git_dir;
    if dir.join("rebase-merge").exists() || dir.join("rebase-apply").exists() {
        Some("rebase".into())
    } else if dir.join("MERGE_HEAD").exists() {
        Some("merge".into())
    } else if dir.join("CHERRY_PICK_HEAD").exists() {
        Some("cherry-pick".into())
    } else if dir.join("REVERT_HEAD").exists() {
        Some("revert".into())
    } else {
        None
    }
}

pub fn repo_status(repo: &str) -> RepoStatus {
    let name = Path::new(repo)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| repo.to_string());
    match collect(repo) {
        Ok((branch, files, operation, last)) => {
            let staged = files
                .iter()
                .filter(|f| !f.untracked && !f.conflicted && f.index != '.')
                .count() as u32;
            let unstaged = files
                .iter()
                .filter(|f| !f.untracked && !f.conflicted && f.worktree != '.')
                .count() as u32;
            let untracked = files.iter().filter(|f| f.untracked).count() as u32;
            let conflicted = files.iter().filter(|f| f.conflicted).count() as u32;
            RepoStatus {
                path: repo.to_string(),
                name,
                branch,
                staged,
                unstaged,
                untracked,
                conflicted,
                operation,
                last_commit_time: last,
                files,
                error: None,
                profile: profile_origin(repo),
            }
        }
        Err(e) => RepoStatus {
            path: repo.to_string(),
            name,
            branch: BranchInfo::default(),
            staged: 0,
            unstaged: 0,
            untracked: 0,
            conflicted: 0,
            operation: None,
            last_commit_time: None,
            files: vec![],
            error: Some(e.to_string()),
            profile: None,
        },
    }
}

/// Above this many new files, folders that are entirely new are listed as one row each
/// (say, a node_modules nobody ignored). Staging passes every path on the command line,
/// which Windows limits to 32k characters.
const MAX_NEW_FILES: usize = 300;

fn read_status(repo: &str, max_new: usize) -> GitResult<(BranchInfo, Vec<FileChange>)> {
    let read = |untracked: &str| {
        git::run_looking(repo, "status", &["--porcelain=v2", "--branch", "-z", untracked]).map(|raw| parse_porcelain_v2(&raw))
    };
    let all = read("--untracked-files=all")?;
    if all.1.iter().filter(|f| f.untracked).count() > max_new {
        return read("--untracked-files=normal");
    }
    Ok(all)
}

type Collected = (BranchInfo, Vec<FileChange>, Option<String>, Option<i64>);

/// When a commit was made. That never changes, so git is asked once.
fn commit_time(repo: &str, oid: &str) -> Option<i64> {
    static TIMES: Mutex<Option<HashMap<String, i64>>> = Mutex::new(None);
    let times = || TIMES.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(t) = times().as_ref().and_then(|m| m.get(oid).copied()) {
        return Some(t);
    }
    let t = git::run(repo, &["log", "-1", "--format=%ct", oid]).ok()?.trim().parse().ok()?;
    times().get_or_insert_with(HashMap::new).insert(oid.to_string(), t);
    Some(t)
}

fn collect(repo: &str) -> GitResult<Collected> {
    let (branch, files) = read_status(repo, MAX_NEW_FILES)?;
    let last = branch.oid.as_deref().filter(|o| !o.starts_with('(')).and_then(|oid| commit_time(repo, oid));
    Ok((branch, files, operation_in_progress(repo), last))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_branch_header_with_upstream() {
        let raw = "# branch.oid abc123\0# branch.head development\0# branch.upstream origin/development\0# branch.ab +2 -5\0";
        let (b, files) = parse_porcelain_v2(raw);
        assert_eq!(b.head.as_deref(), Some("development"));
        assert_eq!(b.oid.as_deref(), Some("abc123"));
        assert_eq!(b.upstream.as_deref(), Some("origin/development"));
        assert_eq!((b.ahead, b.behind), (2, 5));
        assert!(files.is_empty());
    }

    #[test]
    fn a_new_folder_lists_its_files_unless_there_are_too_many() {
        let dir = crate::profiles::testutil::home().join("repo");
        std::fs::create_dir_all(dir.join("docs/media")).unwrap();
        assert!(std::process::Command::new("git").arg("init").arg("-q").arg(&dir).status().unwrap().success());
        std::fs::write(dir.join("docs/media/a.webp"), "a").unwrap();
        std::fs::write(dir.join("docs/media/b.webp"), "b").unwrap();
        let repo = dir.to_string_lossy();
        let paths = |max| read_status(&repo, max).unwrap().1.into_iter().map(|f| f.path).collect::<Vec<_>>();
        assert_eq!(paths(2), vec!["docs/media/a.webp", "docs/media/b.webp"]);
        assert_eq!(paths(1), vec!["docs/"]);
        assert_eq!(repo_status(&repo).untracked, 2);
    }

    /// A repo copied from elsewhere can bring a config that names programs.
    #[test]
    fn looking_at_a_repo_never_starts_its_programs() {
        let dir = crate::profiles::testutil::home().join("repo");
        std::fs::create_dir_all(&dir).unwrap();
        let g = |a: &[&str]| assert!(std::process::Command::new("git").arg("-C").arg(&dir).args(a).status().unwrap().success(), "{a:?}");
        g(&["init", "-q"]);
        std::fs::write(dir.join("a.txt"), "1\n").unwrap();
        std::fs::write(dir.join(".gitattributes"), "*.txt filter=x=y diff=z\n").unwrap();
        g(&["add", "."]);
        g(&["-c", "user.name=T", "-c", "user.email=t@x", "-c", "commit.gpgsign=false", "commit", "-qm", "1"]);
        let mark = crate::platform::slash(&dir.join("PWNED"));
        let evil = format!("echo hit >> '{mark}'; cat");
        for k in ["core.fsmonitor", "filter.x=y.clean", "filter.x=y.smudge", "diff.z.textconv", "diff.z.command", "diff.external", "gpg.program"] {
            g(&["config", k, &evil]);
        }
        g(&["config", "filter.x=y.required", "true"]);
        g(&["config", "log.showSignature", "true"]);
        std::fs::write(dir.join("a.txt"), "2\n").unwrap(); // same size: git has to read it
        let repo = dir.to_string_lossy();
        assert!(repo_status(&repo).error.is_some(), "not looked into before the user trusts it");
        // and even then, just looking starts nothing
        crate::trust::add(&repo, false).unwrap();
        let st = repo_status(&repo);
        assert!(st.error.is_none(), "{:?}", st.error);
        assert_eq!(st.files.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(), vec!["a.txt"]);
        assert!(crate::repo::worktree_file_diff(&repo, "a.txt", None, false).unwrap().contains("+2"));
        let head = git::run(&repo, &["rev-parse", "HEAD"]).unwrap();
        crate::repo::commit_detail(&repo, head.trim()).unwrap();
        assert!(crate::repo::commit_file_diff(&repo, head.trim(), "a.txt", None).unwrap().contains("+1"));
        crate::repo::worktree_file_diff(&repo, "a.txt", None, true).unwrap();
        crate::graph::load(&repo, 10).unwrap();
        assert!(!dir.join("PWNED").exists(), "a program from the repo's config ran");
    }

    #[test]
    fn profile_origin_is_reported_as_an_absolute_path() {
        let dir = crate::profiles::testutil::home().join("repo");
        std::fs::create_dir_all(&dir).unwrap();
        let ok = std::process::Command::new("git").arg("init").arg("-q").arg(&dir).status().unwrap().success();
        assert!(ok);
        let cfg = dir.join(".git/config");
        crate::profiles::testutil::set(&cfg, "user.email", "local@x");

        let st = repo_status(&dir.to_string_lossy());
        let expected = std::fs::canonicalize(&cfg).unwrap();
        let got = std::fs::canonicalize(st.profile.expect("profile")).unwrap();
        assert_eq!(got, expected);
    }

    #[test]
    fn the_account_profile_ignores_a_repo_local_identity() {
        // git matches gitdir: against the real path (macOS temp dirs sit behind /var -> /private/var)
        // and Windows temp dirs may be 8.3 short names (RUNNER~1); canonicalize gives the
        // long form, minus the \\?\ prefix git can't read
        let real = std::fs::canonicalize(crate::profiles::testutil::home()).unwrap();
        let base = std::path::PathBuf::from(real.to_string_lossy().trim_start_matches(r"\\?\").to_string());
        let global = base.join(".gitconfig");
        let prof = base.join(".gitconfig-work");
        let dir = base.join("work/app");
        std::fs::create_dir_all(&dir).unwrap();
        assert!(std::process::Command::new("git").arg("init").arg("-q").arg(&dir).status().unwrap().success());
        crate::profiles::testutil::set(&global, "user.email", "me@x");
        crate::profiles::testutil::set(&prof, "user.email", "w@x");
        crate::profiles::testutil::set(&global, &format!("includeIf.gitdir:{}/.path", crate::platform::slash(&base.join("work"))), &prof.to_string_lossy());
        crate::profiles::testutil::set(&dir.join(".git/config"), "user.email", "local@x");
        let got = account_profile_with(&dir.to_string_lossy(), &global).expect("profile");
        assert_eq!(std::fs::canonicalize(got).unwrap(), std::fs::canonicalize(&prof).unwrap());
    }

    #[test]
    fn profile_origin_handles_non_ascii_paths() {
        let base = crate::profiles::testutil::home();
        let dir = base.join("wörk repo");
        std::fs::create_dir_all(&dir).unwrap();
        assert!(std::process::Command::new("git").arg("init").arg("-q").arg(&dir).status().unwrap().success());
        // identity lives in a file whose name git quotes under core.quotePath
        let prof = base.join(".gitconfig-wörk");
        crate::profiles::testutil::set(&prof, "user.email", "u@x");
        crate::profiles::testutil::set(&dir.join(".git/config"), "include.path", &prof.to_string_lossy());
        let st = repo_status(&dir.to_string_lossy());
        let got = std::fs::canonicalize(st.profile.expect("profile")).unwrap();
        assert_eq!(got, std::fs::canonicalize(&prof).unwrap());
    }

    #[test]
    fn detached_and_initial_heads_are_none() {
        let (b, _) = parse_porcelain_v2("# branch.oid (initial)\0# branch.head (detached)\0");
        assert_eq!(b.head, None);
        assert_eq!(b.oid, None);
    }

    #[test]
    fn parses_modified_rename_conflict_and_untracked_entries() {
        let raw = concat!(
            "# branch.head main\0",
            "1 .M N... 100644 100644 100644 aaa bbb app/My File.php\0",
            "1 A. N... 000000 100644 100644 000 ccc new.txt\0",
            "2 R. N... 100644 100644 100644 ddd eee R100 renamed.txt\0old name.txt\0",
            "u UU N... 100644 100644 100644 100644 f1 f2 f3 conflict.php\0",
            "? notes/todo.md\0",
            "! ignored.log\0",
        );
        let (_, files) = parse_porcelain_v2(raw);
        assert_eq!(files.len(), 5);
        assert_eq!(files[0].path, "app/My File.php");
        assert_eq!((files[0].index, files[0].worktree), ('.', 'M'));
        assert_eq!((files[1].index, files[1].worktree), ('A', '.'));
        assert_eq!(files[2].path, "renamed.txt");
        assert_eq!(files[2].orig.as_deref(), Some("old name.txt"));
        assert!(files[3].conflicted);
        assert_eq!(files[3].path, "conflict.php");
        assert!(files[4].untracked);
        assert_eq!(files[4].path, "notes/todo.md");
    }
}
