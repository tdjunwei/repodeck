//! Profiles = git `includeIf "gitdir:<folder>/"` entries in the global config,
//! plus the identity in each included file. Everything is read and written
//! through `git config --file`, never by editing config text.

use serde::{Deserialize, Serialize};
use std::fs::OpenOptions;
use std::path::{Path, PathBuf};

use crate::git::{self, GitError, GitResult};
use crate::platform::slash;

/// A username git should use for HTTPS on one hosting service.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    /// e.g. "github.com", "gitlab.com", "bitbucket.org", "git.company.com"
    pub host: String,
    pub username: String,
}

pub fn account_key(host: &str) -> String {
    format!("credential.https://{host}.username")
}

/// " https://GitLab.com/ " -> "gitlab.com"
fn normalize_host(h: &str) -> Option<String> {
    let h = h.trim().to_lowercase();
    let h = h.strip_prefix("https://").or_else(|| h.strip_prefix("http://")).unwrap_or(&h);
    let h = h.trim_matches('/').to_string();
    (!h.is_empty()).then_some(h)
}

/// The per-host usernames set in one config file, sorted by host.
pub(crate) fn accounts_in(file: &Path) -> GitResult<Vec<Account>> {
    Ok(accounts_of(&entries(file, r"^credential\.https://.*\.username$")?))
}

fn accounts_of(entries: &[(String, String)]) -> Vec<Account> {
    let mut list: Vec<Account> = entries
        .iter()
        .filter_map(|(key, value)| {
            let host = key.strip_prefix("credential.https://")?.strip_suffix(".username")?;
            Some(Account { host: host.to_string(), username: value.to_string() })
        })
        .collect();
    list.sort_by(|a, b| a.host.cmp(&b.host));
    list
}

/// (key, value) of every entry whose key matches, in file order. One git for
/// all of them: starting git is what takes the time, on Windows above all.
fn entries(file: &Path, pattern: &str) -> GitResult<Vec<(String, String)>> {
    let f = file.to_string_lossy();
    let (code, out) = git::run_plain(&["config", "--file", &f, "-z", "--get-regexp", pattern])?;
    if code != 0 {
        return Ok(vec![]);
    }
    Ok(out.split('\0').filter_map(|r| r.split_once('\n')).map(|(k, v)| (k.to_string(), v.to_string())).collect())
}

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
    /// HTTPS push accounts per hosting service.
    pub accounts: Vec<Account>,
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
        Ok(rest) => format!("~/{}", slash(rest)),
        Err(_) => slash(path),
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
    Ok(entries(global, r"^includeif\..*\.path$")?
        .into_iter()
        .filter_map(|(key, value)| {
            let cond = key.strip_prefix("includeif.")?.strip_suffix(".path")?;
            Some((cond.to_string(), value))
        })
        .collect())
}

fn read(file: &Path, home: &Path, is_default: bool) -> GitResult<Profile> {
    let all = entries(file, r"^(user\.(name|email)|credential\.https://.*\.username)$")?;
    // the last one counts, as for git
    let get = |key: &str| all.iter().rfind(|(k, _)| k == key).map(|(_, v)| v.trim().to_string()).filter(|v| !v.is_empty());
    Ok(Profile {
        id: slash(file),
        display_path: display(file, home),
        label: if is_default { "Default".into() } else { label_of(file) },
        user_name: get("user.name"),
        user_email: get("user.email"),
        accounts: accounts_of(&all),
        folders: vec![],
        other_conditions: vec![],
        writable: writable(file),
        is_default,
    })
}

pub fn list(global: &Path, home: &Path) -> GitResult<Vec<Profile>> {
    let mut out = vec![read(global, home, true)?];
    out.extend(included(global, home, includes(global)?)?);
    Ok(out)
}

/// The profiles these includeIf entries point at, sorted by label.
fn included(global: &Path, home: &Path, includes: Vec<(String, String)>) -> GitResult<Vec<Profile>> {
    let mut extra: Vec<Profile> = vec![];
    for (cond, value) in includes {
        let file = expand(&value, home, global);
        let id = slash(&file);
        let idx = match extra.iter().position(|p| p.id == id) {
            Some(i) => i,
            None => {
                extra.push(read(&file, home, false)?);
                extra.len() - 1
            }
        };
        match cond.strip_prefix("gitdir:") {
            // Windows users (and other tools) may write gitdir:C:\x; show it as git reads it
            Some(dir) => {
                let dir = if cfg!(windows) { dir.replace('\\', "/") } else { dir.to_string() };
                extra[idx].folders.push(dir.trim_end_matches('/').to_string())
            }
            None => extra[idx].other_conditions.push(cond),
        }
    }
    extra.sort_by_key(|p| p.label.to_lowercase());
    Ok(extra)
}

// ---------------------------------------------------------------- writing

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileInput {
    /// None creates a new profile; the global config path edits the Default profile.
    pub id: Option<String>,
    pub label: String,
    /// Empty strings mean "unset".
    pub user_name: String,
    pub user_email: String,
    pub accounts: Vec<Account>,
    pub folders: Vec<String>,
}

pub fn slug(label: &str) -> String {
    let mut out = String::new();
    for ch in label.trim().to_lowercase().chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch);
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_matches('-').to_string()
}

pub(crate) fn git_file(file: &Path, args: &[&str]) -> GitResult<()> {
    let f = file.to_string_lossy();
    let mut all = vec!["config", "--file", f.as_ref()];
    all.extend_from_slice(args);
    let (code, _) = git::run_plain(&all)?;
    if code != 0 {
        return Err(GitError::Failed(format!("git config {} failed", args.join(" "))));
    }
    Ok(())
}

/// Set the HTTPS push username for one host in a profile file.
pub fn set_account(file: &Path, host: &str, username: &str) -> GitResult<()> {
    set_or_unset(file, &account_key(host), username)
}

fn set_or_unset(file: &Path, key: &str, value: &str) -> GitResult<()> {
    let value = value.trim();
    if value.is_empty() {
        if file_get(file, key)?.is_some() {
            git_file(file, &["--unset-all", key])?;
        }
        Ok(())
    } else {
        git_file(file, &["--replace-all", key, value])
    }
}

fn require_writable(file: &Path, home: &Path) -> GitResult<()> {
    if writable(file) {
        Ok(())
    } else if cfg!(windows) {
        Err(GitError::Failed(format!(
            "RepoDeck can't write {}. It is read-only or belongs to another user; in File Explorer, open its Properties, turn off Read-only and try again.",
            display(file, home)
        )))
    } else {
        Err(GitError::Failed(format!(
            "RepoDeck can't write {}. It is probably owned by another user; run this in Terminal and try again:\n  sudo chown $(whoami) \"{}\"",
            display(file, home),
            file.display()
        )))
    }
}

fn backup(file: &Path) -> GitResult<()> {
    if file.exists() {
        let mut bak = file.as_os_str().to_owned();
        bak.push(".repodeck-bak");
        std::fs::copy(file, PathBuf::from(bak))?;
    }
    Ok(())
}

fn normalize_folders(folders: &[String]) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for f in folders {
        // folder pickers on Windows return backslashes; git config wants "/".
        // Elsewhere a backslash is a real character (and a wildcard to git).
        let f = f.trim();
        let f = if cfg!(windows) { f.replace('\\', "/") } else { f.to_string() };
        let f = f.trim_end_matches('/').to_string();
        if !f.is_empty() && !out.contains(&f) {
            out.push(f);
        }
    }
    out
}

fn include_key(folder: &str) -> String {
    format!("includeIf.gitdir:{folder}/.path")
}

fn find(global: &Path, home: &Path, id: &str) -> GitResult<Profile> {
    let mut own = includes(global)?;
    own.retain(|(_, value)| slash(&expand(value, home, global)) == id);
    included(global, home, own)?
        .pop()
        .ok_or_else(|| GitError::Failed(format!("profile {id} not found")))
}

/// Characters git's `gitdir:` treats as a wildmatch pattern.
const GLOB_CHARS: &[char] = &['[', ']', '*', '?', '\\'];

fn expand_folder(f: &str, home: &Path) -> String {
    match f.strip_prefix("~/") {
        Some(rest) => slash(&home.join(rest)),
        None => f.to_string(),
    }
}

fn overlaps(a: &str, b: &str) -> bool {
    a == b || a.starts_with(&format!("{b}/")) || b.starts_with(&format!("{a}/"))
}

/// Everything that can be checked without writing: a failed check changes nothing.
fn validate(global: &Path, home: &Path, own_id: Option<&str>, folders: &[String], includes: &[(String, String)]) -> GitResult<()> {
    if folders.is_empty() {
        return Err(GitError::Failed("Add at least one folder for this profile.".into()));
    }
    if let Some(f) = folders.iter().find(|f| f.contains(GLOB_CHARS)) {
        return Err(GitError::Failed(format!(
            "{f} contains wildcard characters ([ ] * ? \\). git would read it as a pattern, so the profile might not apply there. Rename the folder or edit ~/.gitconfig by hand."
        )));
    }
    for (cond, value) in includes {
        let other = expand(value, home, global);
        let Some(g) = cond.strip_prefix("gitdir:") else { continue };
        if Some(slash(&other).as_str()) == own_id {
            continue;
        }
        let g = if cfg!(windows) { g.replace('\\', "/") } else { g.to_string() };
        let g = g.trim_end_matches('/');
        let g_abs = expand_folder(g, home);
        if let Some(f) = folders.iter().find(|f| overlaps(&expand_folder(f, home), &g_abs)) {
            return Err(GitError::Failed(format!(
                "{f} overlaps {g}, which belongs to profile \"{}\". git uses whichever rule comes last, so RepoDeck doesn't allow overlapping folders.",
                label_of(&other)
            )));
        }
    }
    Ok(())
}

pub fn save(global: &Path, home: &Path, input: &ProfileInput) -> GitResult<Profile> {
    let global_id = slash(global);
    if input.id.as_deref() == Some(global_id.as_str()) {
        return Err(GitError::Failed(format!(
            "The Default profile is read-only here. Change it with `git config --global user.email …`, or edit {}.",
            display(global, home)
        )));
    }

    let folders = normalize_folders(&input.folders);
    let before = includes(global)?;
    validate(global, home, input.id.as_deref(), &folders, &before)?;

    // (raw condition, raw value, folder) of this profile's existing gitdir: entries
    let (file, value, current) = match &input.id {
        None => {
            let s = slug(&input.label);
            if s.is_empty() {
                return Err(GitError::Failed("Give the profile a name.".into()));
            }
            let file = home.join(format!(".gitconfig-{s}"));
            if file.exists() {
                return Err(GitError::Failed(format!("{} already exists.", display(&file, home))));
            }
            (file, format!("~/.gitconfig-{s}"), vec![])
        }
        Some(id) => {
            let file = PathBuf::from(id);
            let current: Vec<(String, String, String)> = before
                .into_iter()
                .filter(|(_, v)| expand(v, home, global) == file)
                .filter_map(|(c, v)| {
                    let folder = c.strip_prefix("gitdir:")?.trim_end_matches('/').to_string();
                    Some((c, v, folder))
                })
                .collect();
            let value = current
                .first()
                .map(|(_, v, _)| v.clone())
                .unwrap_or_else(|| display(&file, home));
            (file, value, current)
        }
    };

    require_writable(&file, home)?;
    require_writable(global, home)?;
    backup(&file)?;
    backup(global)?;

    set_or_unset(&file, "user.name", &input.user_name)?;
    set_or_unset(&file, "user.email", &input.user_email)?;
    // accounts: one username per host; hosts that were dropped are unset
    let mut wanted: Vec<Account> = vec![];
    for a in &input.accounts {
        let (Some(host), user) = (normalize_host(&a.host), a.username.trim()) else { continue };
        if user.is_empty() || wanted.iter().any(|w| w.host == host) {
            continue;
        }
        wanted.push(Account { host, username: user.to_string() });
    }
    if file.exists() {
        for old in accounts_in(&file)? {
            if !wanted.iter().any(|w| w.host == old.host) {
                git_file(&file, &["--unset-all", &account_key(&old.host)])?;
            }
        }
    }
    for a in &wanted {
        set_or_unset(&file, &account_key(&a.host), &a.username)?;
    }
    if !file.exists() {
        std::fs::write(&file, "")?;
    }

    // remove exactly the entries that were there, in the spelling they were written
    for (cond, raw, _) in current.iter().filter(|(_, _, f)| !folders.contains(f)) {
        git_file(global, &["--fixed-value", "--unset-all", &format!("includeIf.{cond}.path"), raw])?;
    }
    for f in folders.iter().filter(|f| !current.iter().any(|(_, _, c)| c == *f)) {
        git_file(global, &["--add", &include_key(f), &value])?;
    }
    find(global, home, &slash(&file))
}

/// Remove a profile's includeIf entries. The profile file itself stays on disk.
pub fn delete(global: &Path, home: &Path, id: &str) -> GitResult<()> {
    if id == slash(global) {
        return Err(GitError::Failed("The Default profile can't be deleted.".into()));
    }
    require_writable(global, home)?;
    backup(global)?;
    let file = PathBuf::from(id);
    for (cond, value) in includes(global)? {
        if expand(&value, home, global) == file {
            git_file(global, &["--fixed-value", "--unset-all", &format!("includeIf.{cond}.path"), &value])?;
        }
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod testutil {
    use std::path::{Path, PathBuf};
    use std::process::Command;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static N: AtomicUsize = AtomicUsize::new(0);

    /// This run's folder for everything the tests write. Removed when the run
    /// ends; one left behind by a run that was killed goes the next time.
    pub fn scratch() -> PathBuf {
        static ROOT: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
        ROOT.get_or_init(|| {
            sweep(&std::env::temp_dir(), std::time::Duration::from_secs(3600));
            let dir = std::env::temp_dir().join(format!("repodeck-test-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            unsafe extern "C" {
                fn atexit(f: extern "C" fn()) -> std::ffi::c_int;
            }
            extern "C" fn clean() {
                let _ = std::fs::remove_dir_all(std::env::temp_dir().join(format!("repodeck-test-{}", std::process::id())));
            }
            unsafe { atexit(clean) };
            dir
        })
        .clone()
    }

    fn sweep(temp: &Path, older_than: std::time::Duration) {
        for e in std::fs::read_dir(temp).into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let ours = ["repodeck-test-", "repodeck-trust-"].iter().any(|p| name.strip_prefix(p).is_some_and(|r| r.starts_with(|c: char| c.is_ascii_digit())));
            let old = e.metadata().is_ok_and(|m| m.is_dir() && m.modified().is_ok_and(|t| t.elapsed().is_ok_and(|a| a > older_than)));
            if ours && old {
                let _ = std::fs::remove_dir_all(e.path());
            }
        }
    }

    #[test]
    fn only_old_test_folders_are_swept() {
        let t = home();
        for d in ["repodeck-test-12-3", "repodeck-trust-9", "repodeck-testing", "someone-elses"] {
            std::fs::create_dir_all(t.join(d)).unwrap();
        }
        sweep(&t, std::time::Duration::from_secs(60));
        assert!(t.join("repodeck-test-12-3").exists(), "another run may be using it");
        std::thread::sleep(std::time::Duration::from_millis(20));
        sweep(&t, std::time::Duration::ZERO);
        assert!(!t.join("repodeck-test-12-3").exists() && !t.join("repodeck-trust-9").exists());
        assert!(t.join("repodeck-testing").exists() && t.join("someone-elses").exists());
    }

    /// A fresh fake HOME with an empty `.gitconfig`.
    pub fn home() -> PathBuf {
        let dir = scratch().join(N.fetch_add(1, Ordering::SeqCst).to_string());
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
        set(&file, "credential.https://gitlab.com.username", "work-gl");

        let list = list(&global, &h).unwrap();
        assert_eq!(list.len(), 2);
        assert!(list[0].is_default);
        assert_eq!(list[0].user_name.as_deref(), Some("Me"));
        let p = &list[1];
        assert!(!p.is_default);
        assert_eq!(p.label, "work");
        assert_eq!(p.id, slash(&file));
        assert_eq!(p.display_path, "~/.gitconfig-work");
        assert_eq!(p.user_email.as_deref(), Some("w@x"));
        assert_eq!(
            p.accounts,
            vec![acct("github.com", "work-gh"), acct("gitlab.com", "work-gl")]
        );
        assert_eq!(p.folders, vec![work.to_string_lossy().to_string().replace('\\', "/")]);
        assert!(p.writable);
    }

    #[test]
    fn reads_values_the_way_git_does() {
        let h = home();
        let f = h.join(".gitconfig-x");
        std::fs::write(&f, "[user]\n\tname = first\n\temail\n[User]\n\tName = \"  last \"\n[credential \"https://b.example\"]\n\tusername = bob\n[credential \"https://a.example\"]\n\tusername = ann\n\thelper = !secret\n").unwrap();
        let p = read(&f, &h, false).unwrap();
        assert_eq!((p.user_name.as_deref(), p.user_email), (Some("last"), None));
        assert_eq!(p.user_name, file_get(&f, "user.name").unwrap());
        assert_eq!(p.accounts, accounts_in(&f).unwrap());
        assert_eq!(p.accounts.iter().map(|a| a.host.as_str()).collect::<Vec<_>>(), ["a.example", "b.example"]);
        let none = read(&h.join("missing"), &h, false).unwrap();
        assert_eq!((none.user_name, none.user_email, none.accounts.len()), (None, None, 0));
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
            vec![a.to_string_lossy().to_string().replace('\\', "/"), c.to_string_lossy().to_string().replace('\\', "/")]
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

    fn acct(host: &str, username: &str) -> Account {
        Account { host: host.into(), username: username.into() }
    }

    /// `gh` is a GitHub username, or "" for no account.
    fn input(id: Option<String>, label: &str, email: &str, gh: &str, folders: Vec<String>) -> ProfileInput {
        ProfileInput {
            id,
            label: label.into(),
            user_name: "Client".into(),
            user_email: email.into(),
            accounts: if gh.is_empty() { vec![] } else { vec![acct("github.com", gh)] },
            folders,
        }
    }

    #[test]
    fn slug_makes_a_safe_file_suffix() {
        assert_eq!(slug("Client A / Prod"), "client-a-prod");
        assert_eq!(slug("  Work  "), "work");
    }

    #[test]
    fn creates_profile_file_and_include() {
        let h = home();
        let global = h.join(".gitconfig");
        let folder = h.join("clients/a");
        let p = save(&global, &h, &input(None, "Client A", "a@x", "a-gh", vec![folder.to_string_lossy().replace('\\', "/").into()])).unwrap();

        let file = h.join(".gitconfig-client-a");
        assert_eq!(p.id, slash(&file));
        assert_eq!(get(&file, "user.email").as_deref(), Some("a@x"));
        assert_eq!(get(&file, &account_key("github.com")).as_deref(), Some("a-gh"));
        // written with forward slashes on every platform, as git expects
        let key = format!("includeIf.gitdir:{}/.path", folder.to_string_lossy().replace('\\', "/"));
        assert_eq!(get(&global, &key).as_deref(), Some("~/.gitconfig-client-a"));
        assert_eq!(list(&global, &h).unwrap()[1].folders, vec![folder.to_string_lossy().to_string().replace('\\', "/")]);
    }

    #[test]
    fn accounts_for_several_hosts_are_kept_separately() {
        let h = home();
        let global = h.join(".gitconfig");
        let f = h.join("m").to_string_lossy().to_string().replace('\\', "/");
        let mut i = input(None, "multi", "m@x", "", vec![f.clone()]);
        i.accounts = vec![acct("github.com", "gh-me"), acct("gitlab.com", "gl-me"), acct("bitbucket.org", "bb-me")];
        let p = save(&global, &h, &i).unwrap();
        assert_eq!(p.accounts.len(), 3);

        let mut i = input(Some(p.id.clone()), "multi", "m@x", "", vec![f]);
        i.accounts = vec![acct("gitlab.com", "gl-new"), acct("github.com", "gh-me")];
        let p = save(&global, &h, &i).unwrap();
        assert_eq!(p.accounts, vec![acct("github.com", "gh-me"), acct("gitlab.com", "gl-new")]);
        let file = std::path::PathBuf::from(&p.id);
        assert_eq!(get(&file, &account_key("bitbucket.org")), None, "dropped host is unset");
    }

    #[test]
    fn account_hosts_are_normalised() {
        let h = home();
        let global = h.join(".gitconfig");
        let f = h.join("n").to_string_lossy().to_string().replace('\\', "/");
        let mut i = input(None, "norm", "n@x", "", vec![f]);
        i.accounts = vec![acct(" https://GitLab.com/ ", "me"), acct("", "nobody"), acct("github.com", "  ")];
        let p = save(&global, &h, &i).unwrap();
        assert_eq!(p.accounts, vec![acct("gitlab.com", "me")]);
    }

    #[test]
    fn profile_needs_a_folder() {
        let h = home();
        let global = h.join(".gitconfig");
        let err = save(&global, &h, &input(None, "lonely", "l@x", "", vec![])).unwrap_err();
        assert!(err.to_string().contains("at least one folder"), "{err}");
        assert!(!h.join(".gitconfig-lonely").exists(), "nothing is written");
    }

    #[test]
    fn creating_over_an_existing_file_is_refused() {
        let h = home();
        let global = h.join(".gitconfig");
        std::fs::write(h.join(".gitconfig-taken"), "").unwrap();
        let dir = h.join("t").to_string_lossy().to_string().replace('\\', "/");
        let err = save(&global, &h, &input(None, "taken", "t@x", "", vec![dir])).unwrap_err();
        assert!(err.to_string().contains("already exists"), "{err}");
    }

    #[test]
    fn edit_moves_folders_and_removes_dropped_accounts() {
        let h = home();
        let global = h.join(".gitconfig");
        let a = h.join("a").to_string_lossy().to_string().replace('\\', "/");
        let b = h.join("b").to_string_lossy().to_string().replace('\\', "/");
        let p = save(&global, &h, &input(None, "c", "c@x", "c-gh", vec![a.clone()])).unwrap();
        let p = save(&global, &h, &input(Some(p.id), "c", "c2@x", "", vec![b.clone()])).unwrap();

        assert_eq!(p.folders, vec![b.clone()]);
        assert_eq!(p.user_email.as_deref(), Some("c2@x"));
        assert!(p.accounts.is_empty());
        assert_eq!(get(&std::path::PathBuf::from(&p.id), &account_key("github.com")), None);
        assert_eq!(get(&global, &format!("includeIf.gitdir:{a}/.path")), None);
        assert_eq!(get(&global, &format!("includeIf.gitdir:{b}/.path")).as_deref(), Some("~/.gitconfig-c"));
    }

    #[test]
    fn folder_paths_always_get_a_trailing_slash() {
        let h = home();
        let global = h.join(".gitconfig");
        let f = h.join("x").to_string_lossy().to_string().replace('\\', "/");
        save(&global, &h, &input(None, "x", "x@x", "", vec![format!("{f}/")])).unwrap();
        assert!(get(&global, &format!("includeIf.gitdir:{f}/.path")).is_some());
        assert!(get(&global, &format!("includeIf.gitdir:{f}//.path")).is_none());
    }

    #[test]
    fn default_profile_is_read_only() {
        let h = home();
        let global = h.join(".gitconfig");
        set(&global, "user.email", "old@x");
        let id = global.to_string_lossy().to_string().replace('\\', "/");
        let err = save(&global, &h, &input(Some(id), "Default", "new@x", "", vec![])).unwrap_err();
        assert!(err.to_string().contains("read-only"), "{err}");
        assert_eq!(get(&global, "user.email").as_deref(), Some("old@x"));
    }

    #[test]
    fn glob_characters_in_folder_are_refused() {
        let h = home();
        let global = h.join(".gitconfig");
        let mut bad_names = vec!["proj[1]", "a*b", "what?"];
        if cfg!(unix) {
            bad_names.push("back\\slash");
        }
        for bad in bad_names {
            // raw path on purpose: the backslash case must reach the check unchanged
            let f = slash(&h).to_string() + "/" + bad;
            let err = save(&global, &h, &input(None, "g", "g@x", "", vec![f])).unwrap_err();
            assert!(err.to_string().contains("wildcard"), "{bad}: {err}");
        }
        assert!(!h.join(".gitconfig-g").exists(), "nothing written");
    }

    #[test]
    fn overlapping_folders_are_refused() {
        let h = home();
        let global = h.join(".gitconfig");
        let client = h.join("code/client").to_string_lossy().to_string().replace('\\', "/");
        let code = h.join("code").to_string_lossy().to_string().replace('\\', "/");
        save(&global, &h, &input(None, "client", "c@x", "", vec![client.clone()])).unwrap();
        for f in [code, client.clone(), format!("{client}/sub")] {
            let err = save(&global, &h, &input(None, "other", "o@x", "", vec![f.clone()])).unwrap_err();
            assert!(err.to_string().contains("client"), "{f}: {err}");
        }
        assert!(!h.join(".gitconfig-other").exists());
        // a sibling folder is fine
        save(&global, &h, &input(None, "other", "o@x", "", vec![h.join("code2").to_string_lossy().replace('\\', "/").into()])).unwrap();
    }

    #[test]
    fn edit_removes_entries_written_in_other_spellings() {
        let h = home();
        let global = h.join(".gitconfig");
        let file = h.join(".gitconfig-legacy");
        set(&file, "user.email", "l@x");
        let a = h.join("a").to_string_lossy().to_string().replace('\\', "/");
        let b = h.join("b").to_string_lossy().to_string().replace('\\', "/");
        // hand-written: no trailing slash, and an absolute path spelling for the same file
        set(&global, &format!("includeIf.gitdir:{a}.path"), "~/.gitconfig-legacy");
        set(&global, &format!("includeIf.gitdir:{b}/.path"), &file.to_string_lossy());
        let id = file.to_string_lossy().to_string().replace('\\', "/");

        let p = save(&global, &h, &input(Some(id), "legacy", "l@x", "", vec![b.clone()])).unwrap();
        assert_eq!(p.folders, vec![b.clone()]);
        assert_eq!(get(&global, &format!("includeIf.gitdir:{a}.path")), None);
        assert!(get(&global, &format!("includeIf.gitdir:{b}/.path")).is_some());
    }

    #[test]
    fn failed_validation_changes_nothing() {
        let h = home();
        let global = h.join(".gitconfig");
        let ok = h.join("ok").to_string_lossy().to_string().replace('\\', "/");
        let p = save(&global, &h, &input(None, "v", "v@x", "", vec![ok.clone()])).unwrap();
        let before = std::fs::read_to_string(&p.id).unwrap();
        let bad = h.join("bad*").to_string_lossy().to_string().replace('\\', "/");
        assert!(save(&global, &h, &input(Some(p.id.clone()), "v", "changed@x", "", vec![ok, bad])).is_err());
        assert_eq!(std::fs::read_to_string(&p.id).unwrap(), before, "identity untouched");
    }

    #[test]
    fn delete_removes_includes_keeps_file() {
        let h = home();
        let global = h.join(".gitconfig");
        let f = h.join("d").to_string_lossy().to_string().replace('\\', "/");
        let p = save(&global, &h, &input(None, "d", "d@x", "", vec![f.clone()])).unwrap();
        delete(&global, &h, &p.id).unwrap();
        assert_eq!(get(&global, &format!("includeIf.gitdir:{f}/.path")), None);
        assert!(std::path::Path::new(&p.id).exists(), "profile file is left on disk");
        assert_eq!(list(&global, &h).unwrap().len(), 1);
    }

    #[test]
    fn backup_written_before_change() {
        let h = home();
        let global = h.join(".gitconfig");
        set(&global, "user.name", "Before");
        save(&global, &h, &input(None, "e", "e@x", "", vec![h.join("e").to_string_lossy().replace('\\', "/").into()])).unwrap();
        let bak = std::fs::read_to_string(h.join(".gitconfig.repodeck-bak")).unwrap();
        assert!(bak.contains("Before") && !bak.contains("includeIf"));
    }

    #[test]
    fn unwritable_file_error_says_what_to_do_on_this_system() {
        let h = home();
        let global = h.join(".gitconfig");
        let dir = h.join("ro").to_string_lossy().to_string().replace('\\', "/");
        let p = save(&global, &h, &input(None, "ro", "r@x", "", vec![dir.clone()])).unwrap();
        let mut readonly = std::fs::metadata(&p.id).unwrap().permissions();
        readonly.set_readonly(true);
        std::fs::set_permissions(&p.id, readonly.clone()).unwrap();
        let err = save(&global, &h, &input(Some(p.id.clone()), "ro", "r2@x", "", vec![dir])).unwrap_err();
        let msg = err.to_string();
        // so that the folder can be removed on Windows
        #[allow(clippy::permissions_set_readonly_false)]
        readonly.set_readonly(false);
        std::fs::set_permissions(&p.id, readonly).unwrap();
        assert!(msg.contains(if cfg!(windows) { "Read-only" } else { "sudo chown" }) && msg.contains(".gitconfig-ro"), "{msg}");
        assert_eq!(msg.contains("chown"), !cfg!(windows), "{msg}");
    }
}
