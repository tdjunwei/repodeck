//! Bringing repos into RepoDeck: clone, init, and opening an existing folder.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::git::{self, GitError, GitResult};

/// "https://github.com/org/my-repo.git" -> "my-repo"
pub fn repo_name_from_url(url: &str) -> Option<String> {
    let last = url
        .trim()
        .trim_end_matches('/')
        .rsplit(['/', ':'])
        .next()?
        .trim_end_matches(".git")
        .to_string();
    (!last.is_empty()).then_some(last)
}

fn check_folder_name(name: &str) -> GitResult<()> {
    if name.is_empty() || name == "." || name == ".." || name.contains('/') {
        return Err(GitError::Failed(format!("\"{name}\" is not a valid folder name.")));
    }
    Ok(())
}

fn ok_or_fail(args: &[&str]) -> GitResult<String> {
    let (code, out) = git::run_plain(args)?;
    if code != 0 {
        return Err(GitError::Failed(format!("git {} failed", args.first().unwrap_or(&""))));
    }
    Ok(out)
}

/// Clone `url` into `parent/name`. Returns the new repo path.
/// Which profile git gives a repo at `parent/name`: make the folder, `git init`
/// it, read where user.email comes from, and remove it again. Git applies its
/// own includeIf rules (~, gitdir/i, symlinks, `..`), so nothing is guessed.
/// `env` is for tests. None when git gives no identity.
pub fn probe_profile(parent: &Path, name: &str, env: &[(&str, &std::ffi::OsStr)]) -> Option<String> {
    let dest = parent.join(name);
    std::fs::create_dir(&dest).ok()?;
    let git = |args: &[&str]| {
        let mut cmd = std::process::Command::new(crate::platform::tool("git"));
        crate::platform::quiet(&mut cmd);
        cmd.env("GIT_TERMINAL_PROMPT", "0").env("LC_ALL", "C").current_dir(&dest).args(args);
        for (k, v) in env {
            cmd.env(k, v);
        }
        cmd.output().ok().filter(|o| o.status.success()).map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
    };
    let origin = git(&["init", "-q"])
        .and_then(|_| git(&["config", "-z", "--show-origin", "--get", "user.email"]))
        .and_then(|out| {
            let o = out.split('\0').next()?.strip_prefix("file:")?.to_string();
            let p = Path::new(&o);
            Some(crate::platform::slash(&if p.is_absolute() { p.to_path_buf() } else { dest.join(p) }))
        });
    let _ = std::fs::remove_dir_all(&dest);
    origin
}

/// Two config file paths name the same file.
pub fn same_profile(a: &str, b: &str) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(x), Ok(y)) => x == y,
        _ if cfg!(windows) => a.eq_ignore_ascii_case(b),
        _ => a == b,
    }
}

/// `account` is the connection id to authenticate with (None: git's normal credentials).
pub fn clone(url: &str, parent: &str, name: &str, account: Option<&str>) -> GitResult<String> {
    check_folder_name(name)?;
    let dest = Path::new(parent).join(name);
    if dest.exists() {
        return Err(GitError::Failed(format!("{} already exists.", dest.display())));
    }
    std::fs::create_dir_all(parent)?;
    // an account clones only where git will give the repo that account's profile
    if let Some(id) = account {
        let conns = crate::accounts::load_checked(&crate::accounts::default_dir())?;
        let c = conns.iter().find(|c| c.id == id).ok_or_else(|| GitError::Failed("That account is no longer connected.".into()))?;
        let home = crate::platform::home_dir();
        let profiles = crate::profiles::list(&crate::profiles::global_config_path(&home), &home)?;
        let label = |pid: &str| profiles.iter().find(|p| same_profile(&p.id, pid)).map(|p| p.label.clone());
        let got = probe_profile(Path::new(parent), name, &[]);
        if !got.as_deref().is_some_and(|g| same_profile(g, &c.profile)) {
            let owner = profiles.iter().find(|p| p.id == c.profile);
            let place = match got.as_deref() {
                Some(g) => format!("this folder gets profile \"{}\"", label(g).unwrap_or_else(|| g.to_string())),
                None => "git gives this folder no identity".to_string(),
            };
            let hint = owner
                .filter(|o| !o.is_default && !o.folders.is_empty())
                .map(|o| format!(" Clone it into {}.", o.folders.join(" or ")))
                .unwrap_or_default();
            return Err(GitError::Failed(format!(
                "{} belongs to profile \"{}\", but {place}.{hint}",
                c.username,
                owner.map(|o| o.label.as_str()).unwrap_or("(removed)")
            )));
        }
    }
    let d = crate::platform::slash(&dest);
    let (code, _) = git::run_plain_network(url.trim(), account, &["clone", "--", url.trim(), &d])?;
    if code != 0 {
        return Err(GitError::Failed("git clone failed".into()));
    }
    Ok(d)
}

/// Create a new repo at `path` (folders are created as needed).
pub fn init(path: &str) -> GitResult<String> {
    let p = PathBuf::from(path);
    if p.join(".git").exists() {
        return Err(GitError::Failed(format!("{path} is already a git repository.")));
    }
    std::fs::create_dir_all(&p)?;
    ok_or_fail(&["init", "-q", "-b", "main", path])?;
    Ok(crate::platform::slash(&p))
}

/// The top folder of the repo containing `path`, if any.
pub fn repo_root(path: &str) -> Option<String> {
    git::run(path, &["rev-parse", "--show-toplevel"])
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

// ---------------------------------------------------------------- GitHub via gh

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RemoteRepo {
    pub full_name: String,
    pub owner: String,
    pub name: String,
    pub clone_url: String,
    pub ssh_url: String,
    pub private: bool,
    pub description: Option<String>,
    pub pushed_at: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GhRepos {
    pub login: String,
    pub repos: Vec<RemoteRepo>,
}

pub fn parse_gh_repos(raw: &str) -> Vec<RemoteRepo> {
    raw.lines()
        .filter(|l| !l.trim().is_empty())
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect()
}

/// The command for a CLI tool (gh, glab); GUI apps on macOS don't get the shell PATH.
pub fn cli_path(name: &str) -> String {
    crate::platform::tool(name)
}

fn gh_binary() -> String {
    cli_path("gh")
}

fn gh(args: &[&str]) -> GitResult<String> {
    let out = crate::platform::quiet(&mut Command::new(gh_binary()))
        .args(args)
        .env("GH_PROMPT_DISABLED", "1")
        .output()
        .map_err(|_| GitError::Failed("GitHub CLI (gh) is not installed. Install it and run `gh auth login` to browse your GitHub repos.".into()))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(GitError::Failed(format!("gh: {err}\nRun `gh auth login` in Terminal if you are not signed in.")));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Repos the signed-in gh account can see (own, collaborator, organisation member).
/// RepoDeck never handles the token; gh does.
pub fn github_repos() -> GitResult<GhRepos> {
    let login = gh(&["api", "user", "--jq", ".login"])?.trim().to_string();
    let raw = gh(&[
        "api",
        "--paginate",
        "user/repos?per_page=100&sort=pushed&affiliation=owner,collaborator,organization_member",
        "--jq",
        ".[] | {fullName: .full_name, owner: .owner.login, name: .name, cloneUrl: .clone_url, sshUrl: .ssh_url, private: .private, description: .description, pushedAt: .pushed_at}",
    ])?;
    Ok(GhRepos { login, repos: parse_gh_repos(&raw) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profiles::testutil::home;
    use std::process::Command;

    fn make_repo(dir: &std::path::Path) {
        std::fs::create_dir_all(dir).unwrap();
        let run = |args: &[&str]| {
            assert!(Command::new("git").arg("-C").arg(dir).args(args).status().unwrap().success());
        };
        run(&["init", "-q", "-b", "main"]);
        run(&["-c", "user.name=t", "-c", "user.email=t@x", "commit", "-q", "--allow-empty", "-m", "first"]);
    }

    #[test]
    fn probing_asks_git_which_profile_a_new_folder_gets() {
        use crate::profiles::testutil::{home, set};
        let h = home();
        let global = h.join(".gitconfig");
        let jesus = h.join(".gitconfig-jesus");
        set(&global, "user.email", "me@x");
        set(&jesus, "user.email", "j@x");
        // written with ~ and differently cased, as people do
        set(&global, "includeIf.gitdir/i:~/jesusproject/.path", &jesus.to_string_lossy());
        std::fs::create_dir_all(h.join("JesusProject")).unwrap();
        std::fs::create_dir_all(h.join("other")).unwrap();
        let env = [("HOME", h.as_os_str()), ("GIT_CONFIG_GLOBAL", global.as_os_str())];
        let canon = |p: &std::path::Path| std::fs::canonicalize(p).unwrap();

        let got = probe_profile(&h.join("JesusProject"), "engine", &env).unwrap();
        assert_eq!(canon(std::path::Path::new(&got)), canon(&jesus));
        assert!(!h.join("JesusProject/engine").exists(), "probe folder removed");

        // .. and doubled slashes do not escape what git itself decides
        let sneaky = h.join("JesusProject/../other");
        let got = probe_profile(&sneaky, "x", &env).unwrap();
        assert_eq!(canon(std::path::Path::new(&got)), canon(&global));
        assert!(probe_profile(&h.join("other"), "x", &[("HOME", h.as_os_str()), ("GIT_CONFIG_GLOBAL", h.join("none").as_os_str())]).is_none(), "no identity anywhere");
    }

    #[test]
    fn same_profile_compares_real_paths() {
        let h = crate::profiles::testutil::home();
        let f = h.join(".gitconfig-j");
        std::fs::write(&f, "").unwrap();
        let via_dots = format!("{}/x/../.gitconfig-j", crate::platform::slash(&h));
        std::fs::create_dir_all(h.join("x")).unwrap();
        assert!(same_profile(&via_dots, &crate::platform::slash(&f)));
        assert!(!same_profile(&crate::platform::slash(&h.join(".gitconfig")), &crate::platform::slash(&f)));
    }

    #[test]
    fn repo_name_from_common_urls() {
        assert_eq!(repo_name_from_url("https://github.com/org/my-repo.git"), Some("my-repo".into()));
        assert_eq!(repo_name_from_url("git@github.com:org/my-repo.git"), Some("my-repo".into()));
        assert_eq!(repo_name_from_url("ssh://git@host:2222/team/app"), Some("app".into()));
        assert_eq!(repo_name_from_url("https://github.com/org/repo/"), Some("repo".into()));
        assert_eq!(repo_name_from_url("/local/path/project.git"), Some("project".into()));
        assert_eq!(repo_name_from_url("   "), None);
    }

    #[test]
    fn clone_into_named_folder() {
        let h = home();
        let src = h.join("src-repo");
        make_repo(&src);
        let dest = clone(&src.to_string_lossy(), &h.join("work").to_string_lossy(), "copy", None).unwrap();
        assert_eq!(dest, crate::platform::slash(&h.join("work/copy")));
        assert!(h.join("work/copy/.git").exists());
    }

    #[test]
    fn clone_refuses_existing_destination() {
        let h = home();
        let src = h.join("src-repo");
        make_repo(&src);
        std::fs::create_dir_all(h.join("work/taken")).unwrap();
        let err = clone(&src.to_string_lossy(), &h.join("work").to_string_lossy(), "taken", None).unwrap_err();
        assert!(err.to_string().contains("already exists"), "{err}");
    }

    #[test]
    fn clone_rejects_names_with_slashes() {
        let h = home();
        let err = clone("https://example.com/a.git", &h.to_string_lossy(), "../evil", None).unwrap_err();
        assert!(err.to_string().contains("folder name"), "{err}");
    }

    #[test]
    fn init_creates_repo_with_main_branch() {
        let h = home();
        let path = init(&h.join("new/proj").to_string_lossy()).unwrap();
        assert!(h.join("new/proj/.git").exists());
        let head = std::fs::read_to_string(h.join("new/proj/.git/HEAD")).unwrap();
        assert!(head.contains("refs/heads/main"), "{head}");
        assert_eq!(path, crate::platform::slash(&h.join("new/proj")));
    }

    #[test]
    fn init_refuses_an_existing_repo() {
        let h = home();
        make_repo(&h.join("r"));
        let err = init(&h.join("r").to_string_lossy()).unwrap_err();
        assert!(err.to_string().contains("already a git repository"), "{err}");
    }

    #[test]
    fn parses_gh_repo_lines() {
        let raw = concat!(
            r#"{"fullName":"Org/api","owner":"Org","name":"api","cloneUrl":"https://github.com/Org/api.git","sshUrl":"git@github.com:Org/api.git","private":true,"description":"API","pushedAt":"2026-12-01T00:00:00Z"}"#,
            "\n",
            r#"{"fullName":"me/tool","owner":"me","name":"tool","cloneUrl":"https://github.com/me/tool.git","sshUrl":"git@github.com:me/tool.git","private":false,"description":null,"pushedAt":"2026-11-01T00:00:00Z"}"#,
            "\n"
        );
        let repos = parse_gh_repos(raw);
        assert_eq!(repos.len(), 2);
        assert_eq!(repos[0].full_name, "Org/api");
        assert!(repos[0].private);
        assert_eq!(repos[1].description, None);
    }

    #[test]
    fn repo_root_finds_toplevel_from_subfolder() {
        let h = home();
        make_repo(&h.join("r"));
        std::fs::create_dir_all(h.join("r/a/b")).unwrap();
        let root = repo_root(&h.join("r/a/b").to_string_lossy()).unwrap();
        assert_eq!(
            std::fs::canonicalize(root).unwrap(),
            std::fs::canonicalize(h.join("r")).unwrap()
        );
        assert_eq!(repo_root(&h.join("not-a-repo").to_string_lossy()), None);
    }
}
