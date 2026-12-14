//! Thin wrapper around the system `git` binary.
//!
//! We shell out instead of linking libgit2 so that everything the user has
//! configured for their terminal (includeIf identities, credential helpers,
//! hooks, LFS filters, SSH config) behaves exactly the same here.

use std::path::Path;
use std::process::{Command, Output};

/// Directories a GUI app launched from Finder does not get on its PATH,
/// but where Homebrew-installed helpers (git-lfs, gpg, ...) live.
const EXTRA_PATH: &[&str] = &["/opt/homebrew/bin", "/usr/local/bin"];

#[derive(Debug, thiserror::Error)]
pub enum GitError {
    #[error("failed to start git: {0}")]
    Spawn(#[from] std::io::Error),
    #[error("{0}")]
    Failed(String),
}

impl serde::Serialize for GitError {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_string())
    }
}

pub type GitResult<T> = Result<T, GitError>;

fn git_binary() -> &'static str {
    for candidate in ["/opt/homebrew/bin/git", "/usr/local/bin/git"] {
        if Path::new(candidate).exists() {
            return candidate;
        }
    }
    "/usr/bin/git"
}

fn command(repo: &str, args: &[&str]) -> Command {
    let mut cmd = base_command();
    cmd.arg("-C").arg(repo).args(args);
    cmd
}

fn base_command() -> Command {
    let mut cmd = Command::new(git_binary());
    let path = std::env::var("PATH").unwrap_or_default();
    let mut parts: Vec<&str> = EXTRA_PATH.to_vec();
    parts.extend(path.split(':').filter(|p| !p.is_empty()));
    cmd.env("PATH", parts.join(":"))
        // never hang waiting for a password prompt the GUI cannot show
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("LC_ALL", "C");
    cmd
}

fn describe_failure(args: &[&str], out: &Output) -> GitError {
    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let msg = if !stderr.is_empty() { stderr } else { stdout };
    GitError::Failed(format!("git {} failed: {}", args.join(" "), msg))
}

/// Run git and return stdout; a non-zero exit becomes an error carrying stderr.
pub fn run(repo: &str, args: &[&str]) -> GitResult<String> {
    let out = command(repo, args).output()?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        Err(describe_failure(args, &out))
    }
}

/// Run git where both stdout and stderr are useful to show the user
/// (fetch/pull/push print progress on stderr).
pub fn run_verbose(repo: &str, args: &[&str]) -> GitResult<String> {
    let out = command(repo, args).output()?;
    let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&out.stderr));
    if out.status.success() {
        Ok(text.trim().to_string())
    } else {
        Err(describe_failure(args, &out))
    }
}

/// Run git and report only whether it succeeded (for probes like `rev-parse --verify`).
pub fn succeeds(repo: &str, args: &[&str]) -> bool {
    command(repo, args)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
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

/// `-c` options that put RepoDeck's credential helper first for one command,
/// then the user's own helpers again in their original order and scope.
/// Nothing here contains a secret: the helper fetches it from the Keychain.
pub fn credential_args(exe: &str, existing: &[(String, String)]) -> Vec<String> {
    let quoted = format!("'{}'", exe.replace('\'', "'\\''"));
    let mut out: Vec<String> = vec![
        "-c".into(),
        "credential.helper=".into(),
        "-c".into(),
        format!("credential.helper=!{quoted} credential"),
    ];
    for (key, value) in existing {
        out.push("-c".into());
        out.push(format!("{key}={value}"));
    }
    out.push("-c".into());
    out.push("credential.https://dev.azure.com.useHttpPath=true".into());
    out
}

/// Parse `git config -z --get-regexp '^credential\..*helper$'`.
pub fn parse_helpers(raw: &str) -> Vec<(String, String)> {
    raw.split('\0')
        .filter(|r| !r.is_empty())
        .map(|r| match r.split_once('\n') {
            Some((k, v)) => (k.to_string(), v.to_string()),
            None => (r.to_string(), String::new()),
        })
        .collect()
}

/// The options to add for a network command, or none when no account is connected.
fn network_options(repo: Option<&str>) -> Vec<String> {
    if crate::accounts::load(&crate::accounts::default_dir()).is_empty() {
        return vec![];
    }
    let Ok(exe) = std::env::current_exe() else { return vec![] };
    let mut cmd = base_command();
    if let Some(r) = repo {
        cmd.arg("-C").arg(r);
    }
    let raw = cmd
        .args(["config", "-z", "--get-regexp", r"^credential\..*helper$"])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default();
    credential_args(&exe.to_string_lossy(), &parse_helpers(&raw))
}

/// fetch / pull / push in a repo, with connected accounts available to git.
pub fn run_network(repo: &str, args: &[&str]) -> GitResult<String> {
    let opts = network_options(Some(repo));
    let mut all: Vec<&str> = opts.iter().map(String::as_str).collect();
    all.extend_from_slice(args);
    run_verbose(repo, &all)
}

/// clone (outside any repo), with connected accounts available to git.
pub fn run_plain_network(args: &[&str]) -> GitResult<(i32, String)> {
    let opts = network_options(None);
    let mut all: Vec<&str> = opts.iter().map(String::as_str).collect();
    all.extend_from_slice(args);
    run_plain(&all)
}

#[cfg(test)]
mod credential_tests {
    use super::*;

    #[test]
    fn puts_repodeck_first_then_the_users_helpers() {
        let existing = vec![
            ("credential.helper".to_string(), "osxkeychain".to_string()),
            ("credential.https://github.com.helper".to_string(), "!gh auth git-credential".to_string()),
        ];
        let args = credential_args("/Apps/Repo Deck.app/Contents/MacOS/repo-deck", &existing);
        assert_eq!(
            args,
            vec![
                "-c", "credential.helper=",
                "-c", "credential.helper=!'/Apps/Repo Deck.app/Contents/MacOS/repo-deck' credential",
                "-c", "credential.helper=osxkeychain",
                "-c", "credential.https://github.com.helper=!gh auth git-credential",
                "-c", "credential.https://dev.azure.com.useHttpPath=true",
            ]
        );
    }

    #[test]
    fn quotes_single_quotes_in_the_path() {
        let args = credential_args("/x/it's/repo-deck", &[]);
        assert_eq!(args[3], "credential.helper=!'/x/it'\\''s/repo-deck' credential");
    }

    #[test]
    fn parses_existing_helper_config() {
        let raw = "credential.helper\nosxkeychain\0credential.https://github.com.helper\n\0credential.https://github.com.helper\n!gh auth git-credential\0";
        assert_eq!(
            parse_helpers(raw),
            vec![
                ("credential.helper".to_string(), "osxkeychain".to_string()),
                ("credential.https://github.com.helper".to_string(), String::new()),
                ("credential.https://github.com.helper".to_string(), "!gh auth git-credential".to_string()),
            ]
        );
    }
}
