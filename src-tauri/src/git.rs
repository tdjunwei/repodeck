//! Thin wrapper around the system `git` binary.
//!
//! We shell out instead of linking libgit2 so that everything the user has
//! configured for their terminal (includeIf identities, credential helpers,
//! hooks, LFS filters, SSH config) behaves exactly the same here.

use std::process::{Command, Output};

#[derive(Debug, thiserror::Error)]
pub enum GitError {
    #[error("failed to start git: {0}")]
    Spawn(#[from] std::io::Error),
    #[error("{0}")]
    Failed(String),
    /// The repo may start programs of its own and the user hasn't trusted it
    /// ("view": not looked into, "act": not changed). The page asks them.
    #[error("REPODECK_UNTRUSTED:{0}")]
    Untrusted(&'static str),
}

impl serde::Serialize for GitError {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_string())
    }
}

pub type GitResult<T> = Result<T, GitError>;

/// A git command in a repo the user trusts, or one with nothing to distrust.
pub fn command(repo: &str, args: &[&str]) -> GitResult<Command> {
    crate::trust::view(repo)?;
    if crate::trust::is_trusted(repo) {
        return Ok(unchecked(repo, args));
    }
    // a repo inside this one has a config and hooks of its own, and may appear with
    // the very commits that are being fetched: stay out of all of them
    let mut all = vec!["-c", "submodule.recurse=false", "-c", "fetch.recurseSubmodules=false", "-c", "push.recurseSubmodules=no"];
    all.extend_from_slice(args);
    Ok(unchecked(repo, &all))
}

fn unchecked(repo: &str, args: &[&str]) -> Command {
    let mut cmd = base_command();
    cmd.arg("-C").arg(repo).args(args);
    cmd
}

/// For trust.rs alone: ask git about a repo nobody vouched for. Only for
/// commands that start nothing (rev-parse, config). None: no answer in time.
pub(crate) fn run_bare(repo: &str, args: &[&str], patience: std::time::Duration) -> GitResult<Option<String>> {
    let mut cmd = unchecked(repo, args);
    cmd.env("GIT_NO_LAZY_FETCH", "1");
    let Some(out) = output_within(cmd, patience)? else { return Ok(None) };
    if out.status.success() { Ok(Some(String::from_utf8_lossy(&out.stdout).into_owned())) } else { Err(describe_failure(args, &out)) }
}

/// One repo that can't be read must not hold up the others in the list.
const STATUS_PATIENCE: std::time::Duration = std::time::Duration::from_secs(60);

/// Run to the end, or None when that takes longer than `patience` (then it is stopped).
fn output_within(mut cmd: Command, patience: std::time::Duration) -> GitResult<Option<Output>> {
    let mut child = cmd
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()?;
    let collect = |from: Option<Box<dyn std::io::Read + Send>>| {
        std::thread::spawn(move || {
            let mut all = vec![];
            let _ = from.map(|mut f| std::io::Read::read_to_end(&mut f, &mut all));
            all
        })
    };
    let out = collect(child.stdout.take().map(|s| Box::new(s) as _));
    let err = collect(child.stderr.take().map(|s| Box::new(s) as _));
    let until = std::time::Instant::now() + patience;
    let status = loop {
        if let Some(s) = child.try_wait()? {
            break s;
        }
        if std::time::Instant::now() > until {
            let _ = child.kill();
            let _ = child.wait();
            return Ok(None);
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    };
    Ok(Some(Output { status, stdout: out.join().unwrap_or_default(), stderr: err.join().unwrap_or_default() }))
}

fn base_command() -> Command {
    let mut cmd = Command::new(crate::platform::tool("git"));
    crate::platform::quiet(&mut cmd);
    // never hang waiting for a password prompt the GUI cannot show
    cmd.env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("LC_ALL", "C");
    // RepoDeck looks into every repo it finds, and these two let a repo's own
    // config start a program just by being looked at
    cmd.args(["-c", "core.fsmonitor=false", "-c", "log.showSignature=false"]);
    // a list of names (mailmap) that never ends, as a pipe, would hold up every log
    cmd.args(["-c", "mailmap.file="]);
    // nor is a repo inside another one looked into: its filters would start
    cmd.args(["-c", "diff.ignoreSubmodules=dirty"]);
    cmd
}

// ---------------------------------------------------------------- programs named by a repo's own config

/// Programs that a repo's own config (not the user's) would start when its
/// files are compared: a repo copied from somewhere, as in a zip, may bring any.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Untrusted {
    /// Config keys to blank, with their value.
    overrides: Vec<(String, String)>,
    textconv: bool,
}

/// git-lfs and git-crypt put their filters in the repo's config themselves.
pub(crate) fn known_filter(value: &str) -> bool {
    let v = value.trim();
    let (program, rest) = match v.strip_prefix('"') {
        Some(r) => r.split_once('"').unwrap_or((r, "")),
        None => v.split_once(' ').unwrap_or((v, "")),
    };
    if !rest.chars().all(|c| c.is_ascii_alphanumeric() || " -_=.%".contains(c)) {
        return false;
    }
    let path = std::path::Path::new(program);
    let name = path.file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let installed = match path.parent().filter(|d| !d.as_os_str().is_empty()) {
        None => true, // found on the user's PATH
        Some(dir) => std::env::split_paths(&crate::platform::search_path()).any(|d| d.is_absolute() && d == dir),
    };
    installed && matches!(name.as_str(), "git-lfs" | "git-crypt")
}

/// `own`: what the repo's own config sets.
pub(crate) fn untrusted_in(own: &[(String, String)]) -> Untrusted {
    let mut out = Untrusted::default();
    // an LFS extension is a program too, started by git-lfs
    let lfs_extended = own.iter().any(|(k, _)| k.starts_with("lfs.extension."));
    for (k, v) in own {
        if k.starts_with("diff.") && k.ends_with(".textconv") {
            out.textconv |= !known_filter(v);
        } else if let Some((filter, _)) = k.strip_prefix("filter.").and_then(|_| k.rsplit_once('.')).filter(|(_, last)| matches!(*last, "clean" | "smudge" | "process")) {
            if lfs_extended || !known_filter(v) {
                out.overrides.push((k.to_string(), String::new()));
                out.overrides.push((format!("{filter}.required"), "false".into()));
            }
        }
    }
    out
}

/// `status`, `diff`, `show`, `log` or `blame` without starting any program the repo's own config names.
/// Nested repos are not looked into: each has a config of its own.
pub fn run_looking(repo: &str, verb: &str, args: &[&str]) -> GitResult<String> {
    run_looking_up_to(repo, verb, args, usize::MAX)
}

/// The same, giving up on output past `max` bytes (a whole log file as a diff).
pub fn run_looking_up_to(repo: &str, verb: &str, args: &[&str], max: usize) -> GitResult<String> {
    let found = crate::trust::known(repo)?.untrusted;
    let mut all = vec!["-c", "core.quotePath=false", "--literal-pathspecs", verb];
    if verb != "blame" {
        all.push("--ignore-submodules=dirty");
    }
    if verb != "status" {
        all.push("--no-ext-diff");
        if found.textconv {
            all.push("--no-textconv");
        }
    }
    all.extend_from_slice(args);
    let mut cmd = command(repo, &all)?;
    if verb == "status" {
        // asked of every repo found: no downloading what a partial clone left out
        cmd.env("GIT_NO_LAZY_FETCH", "1");
    }
    // in the environment, not as -c: a filter's name may contain "="
    cmd.env("GIT_CONFIG_COUNT", found.overrides.len().to_string());
    for (i, (k, v)) in found.overrides.iter().enumerate() {
        cmd.env(format!("GIT_CONFIG_KEY_{i}"), k).env(format!("GIT_CONFIG_VALUE_{i}"), v);
    }
    let (out, cut) = if verb == "status" {
        match output_within(cmd, STATUS_PATIENCE)? {
            Some(out) => (out, false),
            None => return Err(GitError::Failed("git status took too long and was stopped.".into())),
        }
    } else {
        output_up_to(cmd, max)?
    };
    if cut || out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        Err(describe_failure(&all, &out))
    }
}

/// Run to the end, or until it has printed `max` bytes (then it is stopped).
fn output_up_to(mut cmd: Command, max: usize) -> GitResult<(Output, bool)> {
    use std::io::Read;
    if max == usize::MAX {
        return Ok((cmd.output()?, false));
    }
    let mut child = cmd.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped()).spawn()?;
    let err = child.stderr.take();
    let err = std::thread::spawn(move || {
        let mut v = vec![];
        let _ = err.map(|e| e.take(1 << 20).read_to_end(&mut v));
        v
    });
    let mut stdout = vec![];
    if let Some(o) = child.stdout.take() {
        o.take(max as u64 + 1).read_to_end(&mut stdout)?;
    }
    let cut = stdout.len() > max;
    if cut {
        let _ = child.kill();
    }
    let status = child.wait()?;
    Ok((Output { status, stdout, stderr: err.join().unwrap_or_default() }, cut))
}

/// A branch, tag or commit as an argument. Names come from other people (a pull
/// request's branch may be called "--upload-pack=…"), and git would read one
/// that starts with a dash as an option.
pub fn check_name(name: &str) -> GitResult<()> {
    if name.starts_with('-') {
        return Err(GitError::Failed(format!("\"{name}\" starts with a dash, which git would read as an option.")));
    }
    Ok(())
}

/// The command as the user would type it, without the options RepoDeck adds.
fn typed<'a>(args: &[&'a str]) -> Vec<&'a str> {
    let mut rest = args;
    loop {
        rest = match rest {
            ["-c", _, tail @ ..] | ["--literal-pathspecs", tail @ ..] => tail,
            _ => return rest.to_vec(),
        };
    }
}

fn describe_failure(args: &[&str], out: &Output) -> GitError {
    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let msg = if !stderr.is_empty() { stderr } else { stdout };
    GitError::Failed(without_logins(&format!("git {} failed: {}", typed(args).join(" "), msg)))
}

/// Addresses without the name and password some have in them: what git says
/// ends up in screenshots and bug reports.
pub(crate) fn without_logins(text: &str) -> String {
    let mut parts = text.split("://");
    let mut out = parts.next().unwrap_or_default().to_string();
    for p in parts {
        let host_ends = p.find(|c: char| c == '/' || c.is_whitespace() || matches!(c, '\'' | '"')).unwrap_or(p.len());
        out.push_str("://");
        out.push_str(p[..host_ends].rfind('@').map_or(p, |at| &p[at + 1..]));
    }
    out
}

/// Run git and return stdout; a non-zero exit becomes an error carrying stderr.
pub fn run(repo: &str, args: &[&str]) -> GitResult<String> {
    let out = command(repo, args)?.output()?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        Err(describe_failure(args, &out))
    }
}

/// Run git where both stdout and stderr are useful to show the user
/// (fetch/pull/push print progress on stderr).
pub fn run_verbose(repo: &str, args: &[&str]) -> GitResult<String> {
    let out = command(repo, args)?.output()?;
    let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&out.stderr));
    if out.status.success() {
        Ok(without_logins(text.trim()))
    } else {
        Err(describe_failure(args, &out))
    }
}

/// Run git and report only whether it succeeded (for probes like `rev-parse --verify`).
pub fn succeeds(repo: &str, args: &[&str]) -> bool {
    command(repo, args).and_then(|mut c| Ok(c.output()?)).is_ok_and(|o| o.status.success())
}

/// Run git outside any repo (for `git config --file …`). Returns the exit code
/// and stdout, so callers can treat "key not found" (code 1) as a normal answer.
pub fn run_plain(args: &[&str]) -> GitResult<(i32, String)> {
    let out = base_command().args(args).output()?;
    let code = out.status.code().unwrap_or(-1);
    if code > 1 {
        return Err(describe_failure(args, &out));
    }
    Ok((code, String::from_utf8_lossy(&out.stdout).into_owned()))
}

// ---------------------------------------------------------------- credentials for network commands

/// `-c` options that make RepoDeck's helper the *only* one for this command.
/// Used only when RepoDeck has the account: then git neither asks nor hands
/// the token to the user's other helpers (no copies in osxkeychain or
/// ~/.git-credentials). The username pins which account answers.
/// Nothing here contains a secret: the helper fetches it from the Keychain.
/// They apply to `site` ("https://github.com") alone; any other host a command
/// reaches keeps the user's own credentials.
pub fn credential_args(exe: &str, account_id: &str, username: &str, azure: bool, site: &str) -> Vec<String> {
    let q = |s: &str| format!("'{}'", s.replace('\'', "'\\''"));
    let mut out: Vec<String> = vec![
        "-c".into(),
        format!("credential.{site}.helper="),
        "-c".into(),
        format!("credential.{site}.helper=!{} credential --account {}", q(exe), q(account_id)),
        "-c".into(),
        format!("credential.{site}.username={username}"),
    ];
    if azure {
        out.push("-c".into());
        out.push("credential.https://dev.azure.com.useHttpPath=true".into());
    }
    out
}

/// ("github.com", "org/app.git") for an HTTPS remote; None for SSH and local paths.
pub fn remote_host_path(url: &str) -> Option<(String, String)> {
    let rest = url.trim().strip_prefix("https://").or_else(|| url.trim().strip_prefix("http://"))?;
    let (auth, path) = rest.split_once('/').unwrap_or((rest, ""));
    let host = auth.rsplit('@').next()?.split(':').next()?.to_lowercase();
    (!host.is_empty()).then(|| (host, path.to_string()))
}

/// "https://host:port" of an HTTP(S) remote, without any user name in it.
fn site_of(url: &str) -> Option<String> {
    let (scheme, rest) = url.trim().split_once("://")?;
    let host = rest.split('/').next()?.rsplit('@').next()?;
    (matches!(scheme, "https" | "http") && !host.is_empty()).then(|| format!("{scheme}://{}", host.to_lowercase()))
}

/// The options for a network command, or none (git behaves as in Terminal)
/// when no connected account should answer for this URL.
fn network_options(repo: Option<&str>, url: &str, account_id: Option<&str>) -> Vec<String> {
    network_options_inner(repo, url, account_id).unwrap_or_default()
}

fn network_options_inner(repo: Option<&str>, url: &str, account_id: Option<&str>) -> Option<Vec<String>> {
    use crate::accounts::{self, helper};
    let list = accounts::load(&accounts::default_dir());
    if list.is_empty() {
        return None;
    }
    let (host, path) = remote_host_path(url).or_else(|| crate::ssh::ssh_host_path(url))?;
    let chosen = match account_id {
        // the user picked the account (Clone dialog)
        Some(id) => list.iter().find(|c| c.id == id && !c.needs_reconnect),
        // the repo's own profile decides, whatever profile is current in the UI
        None => {
            let r = repo?;
            let profile = crate::status::account_profile(r)?;
            let username = run(r, &["config", "--get", &format!("credential.https://{host}.username")])
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            helper::choose_for_profile(&list, &profile, &host, &path, username.as_deref())
        }
    };
    let c = chosen?;
    let exe = std::env::current_exe().ok()?;
    Some(options_for(c, url, &crate::platform::slash(&exe)))
}

/// What to add to a network command for this account: its SSH key for an
/// SSH remote, RepoDeck's credential helper for HTTPS.
pub fn options_for(c: &crate::accounts::Connection, url: &str, exe: &str) -> Vec<String> {
    if crate::ssh::ssh_host_path(url).is_some() {
        return match &c.ssh_key {
            Some(k) => vec!["-c".into(), format!("core.sshCommand={}", crate::ssh::ssh_command(k))],
            None => vec![],
        };
    }
    match site_of(url) {
        // never a token over plain http, unless the account itself was connected that way
        Some(site) if site.starts_with("https://") || c.allows_http() => {
            credential_args(exe, &c.id, &c.username, c.host == "dev.azure.com", &site)
        }
        _ => vec![],
    }
}

/// fetch / pull / push in a repo against `remote`, with RepoDeck's account when it has one.
pub fn run_network(repo: &str, remote: &str, args: &[&str]) -> GitResult<String> {
    let url = run(repo, &["remote", "get-url", remote]).unwrap_or_default();
    let opts = network_options(Some(repo), url.trim(), None);
    let mut all: Vec<&str> = opts.iter().map(String::as_str).collect();
    all.extend_from_slice(args);
    run_verbose(repo, &all)
}

/// clone (outside any repo); `account_id` is the connection the user chose.
pub fn run_plain_network(url: &str, account_id: Option<&str>, args: &[&str]) -> GitResult<(i32, String)> {
    let opts = network_options(None, url, account_id);
    let mut all: Vec<&str> = opts.iter().map(String::as_str).collect();
    all.extend_from_slice(args);
    run_plain(&all)
}

#[cfg(test)]
mod credential_tests {
    use super::*;

    #[test]
    fn only_repodeck_answers_and_names_the_exact_account() {
        let args = credential_args("/Apps/Repo Deck.app/Contents/MacOS/repo-deck", "/h/.gitconfig-j|github.com/alice", "alice", false, "https://github.com");
        assert_eq!(
            args,
            vec![
                "-c", "credential.https://github.com.helper=",
                "-c", "credential.https://github.com.helper=!'/Apps/Repo Deck.app/Contents/MacOS/repo-deck' credential --account '/h/.gitconfig-j|github.com/alice'",
                "-c", "credential.https://github.com.username=alice",
            ]
        );
    }

    #[test]
    fn ssh_remotes_get_the_accounts_key_and_no_credential_helper() {
        let mut c = crate::accounts::Connection {
            id: "/h/p|github.com/me".into(),
            provider: crate::accounts::Provider::Github,
            host: "github.com".into(),
            username: "me".into(),
            method: crate::accounts::Method::Cli,
            orgs: vec![],
            client_id: None,
            needs_reconnect: false,
            login: None,
            profile: "/h/p".into(),
            ssh_key: Some("/h/.ssh/k".into()),
            base_url: None,
        };
        assert_eq!(
            options_for(&c, "git@github.com:o/r.git", "/x/repo-deck"),
            vec!["-c", "core.sshCommand=ssh -i '/h/.ssh/k' -o IdentitiesOnly=yes"]
        );
        assert_eq!(options_for(&c, "https://me@github.com/o/r.git", "/x/repo-deck")[1], "credential.https://github.com.helper=");
        assert!(options_for(&c, "http://github.com/o/r.git", "/x/repo-deck").is_empty(), "no token over plain http");
        c.ssh_key = None;
        assert!(options_for(&c, "git@github.com:o/r.git", "/x/repo-deck").is_empty(), "no key: ssh as in Terminal");
    }

    #[test]
    fn azure_adds_use_http_path_only_for_its_own_command() {
        let args = credential_args("/x/repo-deck", "id", "me@corp", true, "https://dev.azure.com");
        assert_eq!(&args[6..], ["-c", "credential.https://dev.azure.com.useHttpPath=true"]);
    }

    #[test]
    fn quotes_single_quotes_in_the_path() {
        let args = credential_args("/x/it's/repo-deck", "/h/it's|github.com/a", "a", false, "https://github.com");
        assert_eq!(args[3], "credential.https://github.com.helper=!'/x/it'\\''s/repo-deck' credential --account '/h/it'\\''s|github.com/a'");
    }

    #[test]
    fn errors_show_the_command_without_internal_options() {
        assert_eq!(typed(&["-c", "credential.https://github.com.helper=!x", "-c", "a=b", "pull", "--rebase", "-c"]), ["pull", "--rebase", "-c"]);
        assert_eq!(typed(&["--literal-pathspecs", "add", "-A"]), ["add", "-A"]);
        assert!(typed(&["-c"]).len() == 1 && typed(&[]).is_empty());
    }

    #[test]
    fn other_hosts_keep_the_users_own_credentials() {
        use std::io::Write;
        let cfg = crate::profiles::testutil::home().join("cfg");
        crate::profiles::testutil::set(&cfg, "credential.helper", "!f() { echo username=mine; echo password=own; }; f");
        let fill = |host: &str| {
            let mut args = credential_args("true", "id", "alice", false, "https://github.com");
            args[3] = "credential.https://github.com.helper=!f() { echo password=repodeck; }; f".into();
            let mut p = Command::new("git")
                .args(&args)
                .args(["credential", "fill"])
                .env("GIT_CONFIG_GLOBAL", &cfg)
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .env("GIT_TERMINAL_PROMPT", "0")
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::piped())
                .spawn()
                .unwrap();
            p.stdin.take().unwrap().write_all(format!("protocol=https\nhost={host}\n\n").as_bytes()).unwrap();
            String::from_utf8(p.wait_with_output().unwrap().stdout).unwrap()
        };
        let ours = fill("github.com");
        assert!(ours.contains("username=alice") && ours.contains("password=repodeck"), "{ours}");
        let other = fill("other.example");
        assert!(other.contains("username=mine") && other.contains("password=own"), "{other}");
    }

    #[test]
    fn programs_in_a_repos_own_config_are_found_and_the_users_are_left_alone() {
        let own = |kv: &[(&str, &str)]| untrusted_in(&kv.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect::<Vec<_>>());
        let u = own(&[("filter.lfs.clean", "git-lfs clean -- %f"), ("filter.a=b.process", "evil"), ("filter.a=b.required", "true"), ("diff.x.textconv", "evil"), ("diff.renames", "true")]);
        assert_eq!(u.overrides, vec![("filter.a=b.process".into(), "".into()), ("filter.a=b.required".into(), "false".into())]);
        assert!(u.textconv);
        assert_eq!(own(&[("filter.lfs.process", "git-lfs filter-process")]), Untrusted::default());
        assert_eq!(own(&[("filter.lfs.process", "git-lfs filter-process"), ("lfs.extension.x.clean", "evil")]).overrides.len(), 2);
        for bad in ["git-lfs clean; evil", "git-lfs $(evil)", "/tmp/repo/git-crypt clean", "./git-lfs clean", "\"git-crypt\" clean & evil"] {
            assert!(!known_filter(bad), "{bad}");
        }
        assert!(known_filter("\"git-crypt\" clean") && known_filter("git-crypt clean --key-name=k"));
    }

    #[test]
    fn host_and_path_from_remote_urls() {
        assert_eq!(remote_host_path("https://github.com/org/app.git"), Some(("github.com".into(), "org/app.git".into())));
        assert_eq!(remote_host_path("https://me@dev.azure.com/org/p/_git/r"), Some(("dev.azure.com".into(), "org/p/_git/r".into())));
        assert_eq!(remote_host_path("git@github.com:org/app.git"), None, "ssh remotes don't use credential helpers");
        assert_eq!(remote_host_path("/local/path"), None);
    }
}
