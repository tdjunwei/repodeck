//! SSH keys per connected account: generate, use an existing one, add the
//! public key to GitHub / GitLab, and tell git which key to use. Never edits
//! ~/.ssh/config.

use crate::git::{GitError, GitResult};
use std::path::{Path, PathBuf};
use std::process::Command;

/// ("github.com", "o/r.git") for an SSH remote; None for HTTPS and local paths.
pub fn ssh_host_path(url: &str) -> Option<(String, String)> {
    let u = url.trim();
    if let Some(rest) = u.strip_prefix("ssh://") {
        let (auth, path) = rest.split_once('/')?;
        let host = auth.rsplit('@').next()?.split(':').next()?.to_lowercase();
        return (!host.is_empty()).then(|| (host, path.to_string()));
    }
    if u.contains("://") {
        return None;
    }
    // scp-like: [user@]host:path (a drive letter like C: is not a host)
    let (left, path) = u.split_once(':')?;
    let host = left.rsplit('@').next()?.to_lowercase();
    if host.len() < 2 || host.contains('/') || path.is_empty() {
        return None;
    }
    Some((host, path.to_string()))
}

/// The ssh command git should run so only this key is offered.
pub fn ssh_command(key: &str) -> String {
    format!("ssh -i '{}' -o IdentitiesOnly=yes", key.replace('\'', "'\\''"))
}

pub fn key_file_name(host: &str, username: &str) -> String {
    let clean = |s: &str| s.chars().map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' { c } else { '_' }).collect::<String>();
    format!("repodeck_{}_{}", clean(host), clean(username))
}

fn keygen() -> Command {
    let mut c = Command::new(crate::platform::tool("ssh-keygen"));
    crate::platform::quiet(&mut c);
    c
}

fn run(mut c: Command, what: &str) -> GitResult<String> {
    let out = c.output().map_err(|e| GitError::Failed(format!("{what}: ssh-keygen is not available ({e}).")))?;
    if !out.status.success() {
        return Err(GitError::Failed(format!("{what}: {}", String::from_utf8_lossy(&out.stderr).trim())));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// A new ed25519 key in `dir` (created 0700), without a passphrase so git can
/// use it unattended; the private file is 0600. An existing file is kept.
pub fn generate_in(dir: &Path, host: &str, username: &str, title: &str) -> GitResult<PathBuf> {
    std::fs::create_dir_all(dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
    }
    let key = dir.join(key_file_name(host, username));
    if key.exists() || key.with_extension("pub").exists() {
        return Err(GitError::Failed(format!("{} already exists; use it with \"Browse for private key\".", key.display())));
    }
    let comment = if title.trim().is_empty() { format!("{username}@{host} (RepoDeck)") } else { title.trim().to_string() };
    let mut c = keygen();
    c.args(["-t", "ed25519", "-q", "-N", "", "-C", &comment, "-f"]).arg(&key);
    run(c, "Generating the key")?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&key, std::fs::Permissions::from_mode(0o600))?;
    }
    Ok(key)
}

pub fn generate(host: &str, username: &str, title: &str) -> GitResult<PathBuf> {
    generate_in(&crate::platform::home_dir().join(".ssh"), host, username, title)
}

/// The public key line for a private key (its .pub file, else derived).
pub fn public_key(private: &Path) -> GitResult<String> {
    let pubfile = PathBuf::from(format!("{}.pub", private.display()));
    if let Ok(t) = std::fs::read_to_string(&pubfile) {
        if !t.trim().is_empty() {
            return Ok(t.trim().to_string());
        }
    }
    if !private.is_file() {
        return Err(GitError::Failed(format!("{} doesn't exist.", private.display())));
    }
    let mut c = keygen();
    // -P "" fails on a passphrase-protected key instead of prompting
    c.args(["-y", "-P", "", "-f"]).arg(private);
    run(c, "Reading the key (a key with a passphrase can't be used unattended)")
}

pub fn fingerprint(private: &Path) -> GitResult<String> {
    let public = public_key(private)?;
    let mut c = keygen();
    c.args(["-l", "-f", "-"]).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
    let mut child = c.spawn().map_err(|e| GitError::Failed(format!("ssh-keygen is not available ({e}).")))?;
    if let Some(mut i) = child.stdin.take() {
        use std::io::Write;
        let _ = i.write_all(public.as_bytes());
    }
    let out = child.wait_with_output()?;
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    text.split_whitespace().nth(1).map(str::to_string).ok_or_else(|| GitError::Failed("Couldn't read the key's fingerprint.".into()))
}

/// Make Terminal git in a profile's folders use this key (core.sshCommand in
/// the profile file, never ~/.ssh/config). Refuses to replace the user's own.
pub fn set_terminal_key(profile_file: &Path, key: &str) -> GitResult<()> {
    let ours = ssh_command(key);
    match crate::profiles::file_get(profile_file, "core.sshCommand")? {
        Some(v) if v == ours => Ok(()),
        // only a value in the exact form RepoDeck writes may be replaced
        Some(v) if !(v.starts_with("ssh -i '") && v.ends_with("' -o IdentitiesOnly=yes")) => Err(GitError::Failed(format!(
            "This profile already sets core.sshCommand to \"{v}\"; RepoDeck left it alone."
        ))),
        _ => crate::profiles::git_file(profile_file, &["core.sshCommand", &ours]),
    }
}

/// Undo set_terminal_key, only when the value is still the one RepoDeck wrote.
pub fn clear_terminal_key(profile_file: &Path, key: &str) -> GitResult<()> {
    if crate::profiles::file_get(profile_file, "core.sshCommand")?.as_deref() == Some(ssh_command(key).as_str()) {
        crate::profiles::git_file(profile_file, &["--unset-all", "core.sshCommand"])?;
    }
    Ok(())
}

/// The page where the user can paste a public key by hand.
pub fn manual_url(provider: &str, host: &str) -> String {
    match provider {
        "gitlab" => format!("https://{host}/-/user_settings/ssh_keys"),
        _ => format!("https://{host}/settings/ssh/new"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ssh_remotes_are_recognised() {
        assert_eq!(ssh_host_path("git@github.com:o/r.git"), Some(("github.com".into(), "o/r.git".into())));
        assert_eq!(ssh_host_path("ssh://git@gitlab.example.com:2222/g/r.git"), Some(("gitlab.example.com".into(), "g/r.git".into())));
        assert_eq!(ssh_host_path("ssh://gitlab.com/g/r"), Some(("gitlab.com".into(), "g/r".into())));
        assert_eq!(ssh_host_path("https://github.com/o/r.git"), None);
        assert_eq!(ssh_host_path("/local/path"), None);
        assert_eq!(ssh_host_path("C:/repo"), None, "a Windows path is not host:path");
    }

    #[test]
    fn the_ssh_command_names_only_that_key() {
        assert_eq!(ssh_command("/Users/me/.ssh/repodeck_github.com_me"), "ssh -i '/Users/me/.ssh/repodeck_github.com_me' -o IdentitiesOnly=yes");
        assert_eq!(ssh_command("/k/it's"), "ssh -i '/k/it'\\''s' -o IdentitiesOnly=yes");
    }

    #[test]
    fn key_file_names_are_safe() {
        assert_eq!(key_file_name("github.com", "dev-zenova"), "repodeck_github.com_dev-zenova");
        assert_eq!(key_file_name("git.corp:8443", "a b/c"), "repodeck_git.corp_8443_a_b_c");
    }

    #[test]
    fn terminal_git_setting_is_written_to_the_profile_and_only_ours_is_removed() {
        use crate::profiles::testutil::{get, home, set};
        let h = home();
        let file = h.join(".gitconfig-work");
        std::fs::write(&file, "").unwrap();
        set_terminal_key(&file, "/k/a").unwrap();
        assert_eq!(get(&file, "core.sshCommand").as_deref(), Some(ssh_command("/k/a").as_str()));
        clear_terminal_key(&file, "/k/other").unwrap();
        assert!(get(&file, "core.sshCommand").is_some(), "someone else's setting stays");
        clear_terminal_key(&file, "/k/a").unwrap();
        assert!(get(&file, "core.sshCommand").is_none());
        set(&file, "core.sshCommand", "ssh -i ~/.ssh/mine");
        assert!(set_terminal_key(&file, "/k/a").is_err(), "never replace the user's own sshCommand");
    }

    #[test]
    fn where_to_add_a_key_by_hand() {
        assert_eq!(manual_url("github", "github.com"), "https://github.com/settings/ssh/new");
        assert_eq!(manual_url("github", "ghe.corp.com"), "https://ghe.corp.com/settings/ssh/new");
        assert_eq!(manual_url("gitlab", "gitlab.com"), "https://gitlab.com/-/user_settings/ssh_keys");
    }

    #[cfg(unix)]
    #[test]
    fn generates_a_key_reads_it_back_and_never_overwrites() {
        let dir = crate::profiles::testutil::home().join(".ssh");
        let key = generate_in(&dir, "github.com", "me", "RepoDeck test").unwrap();
        assert!(key.ends_with("repodeck_github.com_me"));
        let public = public_key(&key).unwrap();
        assert!(public.starts_with("ssh-ed25519 "), "{public}");
        assert!(fingerprint(&key).unwrap().starts_with("SHA256:"));
        let mode = std::fs::metadata(&key).map(|m| std::os::unix::fs::PermissionsExt::mode(&m.permissions()) & 0o777).unwrap();
        assert_eq!(mode, 0o600);
        assert!(generate_in(&dir, "github.com", "me", "again").is_err(), "an existing key is kept");
        assert!(public_key(&dir.join("missing")).is_err());
    }
}
