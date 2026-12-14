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
