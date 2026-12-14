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
fn inside(path: &str, folder: &str) -> bool {
    let f = folder.trim_end_matches('/');
    path == f || path.starts_with(&format!("{f}/"))
}

/// An account that a profile names for this host may only clone into that
/// profile's folders, and a folder whose profile names another account for
/// this host refuses this one. Keeps, say, a client account's repos out of
/// your personal folders and the other way round.
pub fn check_clone_identity(
    profiles: &[crate::profiles::Profile],
    host: &str,
    username: &str,
    dest: &str,
) -> Result<(), String> {
    let same = |a: &crate::profiles::Account| a.host.eq_ignore_ascii_case(host) && a.username.eq_ignore_ascii_case(username);
    let owner = profiles.iter().find(|p| !p.is_default && p.accounts.iter().any(same));
    let at_dest = profiles.iter().find(|p| !p.is_default && p.folders.iter().any(|f| inside(dest, f)));
    if let Some(o) = owner {
        if at_dest.map(|p| &p.id) != Some(&o.id) {
            return Err(format!(
                "{username} belongs to profile \"{}\". Clone it into {}.",
                o.label,
                o.folders.join(" or ")
            ));
        }
        return Ok(());
    }
    if let Some(p) = at_dest {
        if let Some(pinned) = p.accounts.iter().find(|a| a.host.eq_ignore_ascii_case(host)) {
            return Err(format!(
                "This folder belongs to profile \"{}\", which uses {} on {host}. {username} can't clone here.",
                p.label, pinned.username
            ));
        }
    }
    Ok(())
}

/// `account` is the connection id to authenticate with (None: git's normal credentials).
pub fn clone(url: &str, parent: &str, name: &str, account: Option<&str>) -> GitResult<String> {
    check_folder_name(name)?;
    let dest = Path::new(parent).join(name);
    if let Some(id) = account {
        let conns = crate::accounts::load_checked(&crate::accounts::default_dir())?;
        let c = conns.iter().find(|c| c.id == id).ok_or_else(|| GitError::Failed("That account is no longer connected.".into()))?;
        let home = crate::platform::home_dir();
        let profiles = crate::profiles::list(&crate::profiles::global_config_path(&home), &home)?;
        check_clone_identity(&profiles, &c.host, &c.username, &crate::platform::slash(&dest)).map_err(GitError::Failed)?;
    }
    if dest.exists() {
        return Err(GitError::Failed(format!("{} already exists.", dest.display())));
    }
    std::fs::create_dir_all(parent)?;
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

    fn prof(id: &str, folders: &[&str], accounts: &[(&str, &str)], default: bool) -> crate::profiles::Profile {
        crate::profiles::Profile {
            id: id.into(),
            display_path: id.into(),
            label: id.trim_start_matches("~/.gitconfig-").into(),
            user_name: None,
            user_email: None,
            accounts: accounts
                .iter()
                .map(|(h, u)| crate::profiles::Account { host: h.to_string(), username: u.to_string() })
                .collect(),
            folders: folders.iter().map(|f| f.to_string()).collect(),
            other_conditions: vec![],
            writable: true,
            is_default: default,
        }
    }

    fn profiles() -> Vec<crate::profiles::Profile> {
        vec![
            prof("~/.gitconfig", &[], &[], true),
            prof("~/.gitconfig-jesus", &["/w/JesusProject"], &[("github.com", "jesuswork95")], false),
            prof("~/.gitconfig-zenova", &["/w/Zenova"], &[("github.com", "dev-zenova")], false),
            prof("~/.gitconfig-revenue", &["/w/RevenueProject"], &[], false),
        ]
    }

    #[test]
    fn an_account_clones_only_into_its_own_profile() {
        let p = profiles();
        assert!(check_clone_identity(&p, "github.com", "jesuswork95", "/w/JesusProject/engine").is_ok());
        assert!(check_clone_identity(&p, "github.com", "JesusWork95", "/w/JesusProject/a/b").is_ok(), "case-insensitive");
        for dest in ["/w/Zenova/x", "/w/RevenueProject/x", "/w/other/x", "/w/JesusProjectX/x"] {
            let err = check_clone_identity(&p, "github.com", "jesuswork95", dest).unwrap_err();
            assert!(err.contains("jesus") && err.contains("/w/JesusProject"), "{dest}: {err}");
        }
    }

    #[test]
    fn a_folder_pinned_to_another_account_refuses_others() {
        let p = profiles();
        let err = check_clone_identity(&p, "github.com", "tdjunwei", "/w/Zenova/x").unwrap_err();
        assert!(err.contains("dev-zenova"), "{err}");
        // no profile claims tdjunwei and the folder pins nothing for github.com
        assert!(check_clone_identity(&p, "github.com", "tdjunwei", "/w/RevenueProject/x").is_ok());
        assert!(check_clone_identity(&p, "github.com", "tdjunwei", "/w/other/x").is_ok());
        // another host is unaffected by github.com pins
        assert!(check_clone_identity(&p, "gitlab.com", "someone", "/w/Zenova/x").is_ok());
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
