//! Profiles = git `includeIf "gitdir:<folder>/"` entries in the global config,
//! plus the identity in each included file. Everything is read and written
//! through `git config --file`, never by editing config text.

use serde::Serialize;
use std::fs::OpenOptions;
use std::path::{Path, PathBuf};

use crate::git::{self, GitResult};

pub const GITHUB_USER_KEY: &str = "credential.https://github.com.username";

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    /// Absolute path of the config file; the global config for the Default profile.
    pub id: String,
    /// The same path with $HOME shown as "~".
    pub display_path: String,
    pub label: String,
    pub user_name: Option<String>,
    pub user_email: Option<String>,
    pub github_user: Option<String>,
    /// Folders from `gitdir:` conditions, without the trailing slash.
    pub folders: Vec<String>,
    /// Any other includeIf conditions pointing at this file (shown read-only).
    pub other_conditions: Vec<String>,
    pub writable: bool,
    pub is_default: bool,
}

pub fn global_config_path(home: &Path) -> PathBuf {
    global_config_path_from(home, std::env::var("GIT_CONFIG_GLOBAL").ok())
}

pub fn global_config_path_from(home: &Path, env: Option<String>) -> PathBuf {
    match env {
        Some(p) if !p.is_empty() => PathBuf::from(p),
        _ => home.join(".gitconfig"),
    }
}

pub(crate) fn file_get(file: &Path, key: &str) -> GitResult<Option<String>> {
    let f = file.to_string_lossy();
    let (code, out) = git::run_plain(&["config", "--file", &f, "--get", key])?;
    Ok((code == 0).then(|| out.trim().to_string()).filter(|s| !s.is_empty()))
}

/// Resolve an includeIf `path` value the way git does.
pub(crate) fn expand(value: &str, home: &Path, global: &Path) -> PathBuf {
    if let Some(rest) = value.strip_prefix("~/") {
        home.join(rest)
    } else if Path::new(value).is_absolute() {
        PathBuf::from(value)
    } else {
        global.parent().unwrap_or(Path::new("/")).join(value)
    }
}

pub(crate) fn display(path: &Path, home: &Path) -> String {
    match path.strip_prefix(home) {
        Ok(rest) => format!("~/{}", rest.display()),
        Err(_) => path.display().to_string(),
    }
}

fn label_of(file: &Path) -> String {
    let name = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    name.strip_prefix(".gitconfig-")
        .or_else(|| name.strip_prefix('.'))
        .unwrap_or(&name)
        .to_string()
}

pub(crate) fn writable(file: &Path) -> bool {
    if file.exists() {
        OpenOptions::new().append(true).open(file).is_ok()
    } else {
        true
    }
}

/// (condition, path value) for every includeIf in the global config, in file order.
pub(crate) fn includes(global: &Path) -> GitResult<Vec<(String, String)>> {
    let g = global.to_string_lossy();
    let (code, out) = git::run_plain(&["config", "--file", &g, "-z", "--get-regexp", r"^includeif\..*\.path$"])?;
    if code != 0 {
        return Ok(vec![]);
    }
    Ok(out
        .split('\0')
        .filter(|r| !r.is_empty())
        .filter_map(|r| {
            let (key, value) = r.split_once('\n')?;
            let cond = key.strip_prefix("includeif.")?.strip_suffix(".path")?;
            Some((cond.to_string(), value.to_string()))
        })
        .collect())
}

fn read(file: &Path, home: &Path, is_default: bool) -> GitResult<Profile> {
    Ok(Profile {
        id: file.to_string_lossy().into_owned(),
        display_path: display(file, home),
        label: if is_default { "Default".into() } else { label_of(file) },
        user_name: file_get(file, "user.name")?,
        user_email: file_get(file, "user.email")?,
        github_user: file_get(file, GITHUB_USER_KEY)?,
        folders: vec![],
        other_conditions: vec![],
        writable: writable(file),
        is_default,
    })
}

pub fn list(global: &Path, home: &Path) -> GitResult<Vec<Profile>> {
    let mut out = vec![read(global, home, true)?];
    let mut extra: Vec<Profile> = vec![];
    for (cond, value) in includes(global)? {
        let file = expand(&value, home, global);
        let id = file.to_string_lossy().into_owned();
        let idx = match extra.iter().position(|p| p.id == id) {
            Some(i) => i,
            None => {
                extra.push(read(&file, home, false)?);
                extra.len() - 1
            }
        };
        match cond.strip_prefix("gitdir:") {
            Some(dir) => extra[idx].folders.push(dir.trim_end_matches('/').to_string()),
            None => extra[idx].other_conditions.push(cond),
        }
    }
    extra.sort_by_key(|p| p.label.to_lowercase());
    out.extend(extra);
    Ok(out)
}

#[cfg(test)]
pub(crate) mod testutil {
    use std::path::{Path, PathBuf};
    use std::process::Command;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static N: AtomicUsize = AtomicUsize::new(0);

    /// A fresh fake HOME with an empty `.gitconfig`.
    pub fn home() -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "repodeck-test-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(".gitconfig"), "").unwrap();
        dir
    }

    pub fn set(file: &Path, key: &str, value: &str) {
        let ok = Command::new("git")
            .args(["config", "--file"])
            .arg(file)
            .args(["--add", key, value])
            .status()
            .unwrap()
            .success();
        assert!(ok, "git config --add {key} {value}");
    }

    pub fn get(file: &Path, key: &str) -> Option<String> {
        let out = Command::new("git")
            .args(["config", "--file"])
            .arg(file)
            .args(["--get-all", key])
            .output()
            .unwrap();
        out.status
            .success()
            .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::testutil::*;
    use super::*;

    #[test]
    fn lists_default_and_included_profiles() {
        let h = home();
        let global = h.join(".gitconfig");
        set(&global, "user.name", "Me");
        set(&global, "user.email", "me@x");
        let work = h.join("work");
        set(&global, &format!("includeIf.gitdir:{}/.path", work.display()), "~/.gitconfig-work");
        let file = h.join(".gitconfig-work");
        set(&file, "user.name", "Work");
        set(&file, "user.email", "w@x");
        set(&file, "credential.https://github.com.username", "work-gh");

        let list = list(&global, &h).unwrap();
        assert_eq!(list.len(), 2);
        assert!(list[0].is_default);
        assert_eq!(list[0].user_name.as_deref(), Some("Me"));
        let p = &list[1];
        assert!(!p.is_default);
        assert_eq!(p.label, "work");
        assert_eq!(p.id, file.to_string_lossy());
        assert_eq!(p.display_path, "~/.gitconfig-work");
        assert_eq!(p.user_email.as_deref(), Some("w@x"));
        assert_eq!(p.github_user.as_deref(), Some("work-gh"));
        assert_eq!(p.folders, vec![work.to_string_lossy().to_string()]);
        assert!(p.writable);
    }

    #[test]
    fn folder_with_spaces_and_shared_file() {
        let h = home();
        let global = h.join(".gitconfig");
        let a = h.join("a b");
        let c = h.join("c");
        set(&global, &format!("includeIf.gitdir:{}/.path", a.display()), "~/.gitconfig-x");
        set(&global, &format!("includeIf.gitdir:{}/.path", c.display()), "~/.gitconfig-x");
        set(&h.join(".gitconfig-x"), "user.name", "X");

        let list = list(&global, &h).unwrap();
        assert_eq!(list.len(), 2, "two folders sharing one file make one profile");
        assert_eq!(
            list[1].folders,
            vec![a.to_string_lossy().to_string(), c.to_string_lossy().to_string()]
        );
    }

    #[test]
    fn other_conditions_are_read_only() {
        let h = home();
        let global = h.join(".gitconfig");
        set(&global, "includeIf.onbranch:main.path", "~/.gitconfig-y");
        set(&h.join(".gitconfig-y"), "user.name", "Y");

        let list = list(&global, &h).unwrap();
        let p = &list[1];
        assert!(p.folders.is_empty());
        assert_eq!(p.other_conditions, vec!["onbranch:main".to_string()]);
    }

    #[test]
    fn global_path_honours_git_config_global() {
        let h = home();
        assert_eq!(global_config_path_from(&h, None), h.join(".gitconfig"));
        assert_eq!(
            global_config_path_from(&h, Some("/tmp/other".into())),
            std::path::PathBuf::from("/tmp/other")
        );
    }
}
