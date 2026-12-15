use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use crate::git::{GitError, GitResult};

/// Keychain / Credential Manager service name; also the app identifier.
pub const SERVICE: &str = crate::platform::APP_ID;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    Github,
    Gitlab,
    Bitbucket,
    Azure,
    /// Jira Cloud or Data Center: issues only, never git credentials.
    Jira,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Method {
    /// Signed in in the browser (device flow).
    Oauth,
    /// A pasted personal access / API token.
    Token,
    /// Delegated to the local `gh` / `glab`; RepoDeck holds no secret.
    Cli,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Connection {
    pub id: String,
    pub provider: Provider,
    /// "github.com", "gitlab.com", "gitlab.company.dev", "bitbucket.org", "dev.azure.com"
    pub host: String,
    pub username: String,
    pub method: Method,
    /// Azure DevOps organizations this connection covers.
    #[serde(default)]
    pub orgs: Vec<String>,
    /// OAuth client ID used to sign in (self-managed GitLab brings its own).
    #[serde(default)]
    pub client_id: Option<String>,
    /// Set when a refresh failed; the user has to sign in again.
    #[serde(default)]
    pub needs_reconnect: bool,
    /// Login used with the token for REST calls where it differs from `username`
    /// (Bitbucket API tokens authenticate with the Atlassian account email).
    #[serde(default)]
    pub login: Option<String>,
    /// The profile this connection belongs to: its config file path
    /// (the global config for Default).
    #[serde(default)]
    pub profile: String,
    /// Private SSH key git uses for this account's SSH remotes.
    #[serde(default)]
    pub ssh_key: Option<String>,
    /// Bitbucket Data Center: the server's root URL with scheme, port and
    /// context path ("https://git.corp:8443/bitbucket"); `host` is its name only.
    #[serde(default)]
    pub base_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Secret {
    pub access_token: String,
    #[serde(default)]
    pub refresh_token: Option<String>,
    /// Unix seconds.
    #[serde(default)]
    pub expires_at: Option<i64>,
}

pub fn secret_key(c: &Connection) -> String {
    format!("{}/{}", c.host, c.username)
}

/// Where RepoDeck keeps its files; the credential helper finds it without Tauri.
pub fn default_dir() -> PathBuf {
    crate::platform::config_dir()
}

fn file(dir: &Path) -> PathBuf {
    dir.join("accounts.json")
}

/// Read-only view for places that can live with "nothing connected".
pub fn load(dir: &Path) -> Vec<Connection> {
    load_checked(dir).unwrap_or_default()
}

impl Connection {
    /// Connected at a plain-http address (a Bitbucket server on an intranet).
    pub fn allows_http(&self) -> bool {
        self.base_url.as_deref().is_some_and(|u| u.starts_with("http://"))
    }
}

/// For read-modify-write: a damaged file is an error, never an empty list
/// that the next save would turn into "all accounts gone".
pub fn load_checked(dir: &Path) -> GitResult<Vec<Connection>> {
    match std::fs::read_to_string(file(dir)) {
        Ok(text) => serde_json::from_str(&text).map_err(|e| {
            GitError::Failed(format!("{} is damaged ({e}). Fix or remove it, then connect again.", file(dir).display()))
        }),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(vec![]),
        Err(e) => Err(e.into()),
    }
}

/// Run `f` holding an exclusive OS lock on `accounts.lock`. The OS releases
/// it if the process dies, so there is no stale-lock guessing.
pub fn with_lock<T>(dir: &Path, f: impl FnOnce() -> T) -> GitResult<T> {
    std::fs::create_dir_all(dir)?;
    let lock = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(dir.join("accounts.lock"))?;
    lock.lock()?;
    let out = f();
    drop(lock);
    Ok(out)
}

pub fn save(dir: &Path, list: &[Connection]) -> GitResult<()> {
    std::fs::create_dir_all(dir)?;
    let json = serde_json::to_string_pretty(list).map_err(|e| GitError::Failed(e.to_string()))?;
    // write then rename, so a crash never leaves half a file
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let tmp = dir.join(format!("accounts.json.{}.{nanos}.tmp", std::process::id()));
    std::fs::write(&tmp, json)?;
    std::fs::rename(tmp, file(dir))?;
    Ok(())
}

pub trait SecretStore: Send + Sync {
    fn get(&self, key: &str) -> Option<Secret>;
    fn set(&self, key: &str, secret: &Secret) -> GitResult<()>;
    fn delete(&self, key: &str) -> GitResult<()>;
}

/// The system secret store: the macOS Keychain, or the Windows Credential
/// Manager. Entries are service `dev.repodeck.app`, account `<host>/<username>`.
pub struct Keychain;

#[cfg(target_os = "macos")]
impl SecretStore for Keychain {
    fn get(&self, key: &str) -> Option<Secret> {
        let bytes = security_framework::passwords::get_generic_password(SERVICE, key).ok()?;
        serde_json::from_slice(&bytes).ok()
    }

    fn set(&self, key: &str, secret: &Secret) -> GitResult<()> {
        let json = serde_json::to_vec(secret).map_err(|e| GitError::Failed(e.to_string()))?;
        security_framework::passwords::set_generic_password(SERVICE, key, &json)
            .map_err(|e| GitError::Failed(format!("Keychain: {e}")))
    }

    fn delete(&self, key: &str) -> GitResult<()> {
        match security_framework::passwords::delete_generic_password(SERVICE, key) {
            Ok(()) => Ok(()),
            // already gone is fine
            Err(e) if e.code() == -25300 => Ok(()),
            Err(e) => Err(GitError::Failed(format!("Keychain: {e}"))),
        }
    }
}

#[cfg(not(target_os = "macos"))]
impl SecretStore for Keychain {
    fn get(&self, key: &str) -> Option<Secret> {
        let json = keyring::Entry::new(SERVICE, key).ok()?.get_password().ok()?;
        serde_json::from_str(&json).ok()
    }

    fn set(&self, key: &str, secret: &Secret) -> GitResult<()> {
        let json = serde_json::to_string(secret).map_err(|e| GitError::Failed(e.to_string()))?;
        keyring::Entry::new(SERVICE, key)
            .and_then(|e| e.set_password(&json))
            .map_err(|e| GitError::Failed(format!("Credential store: {e}")))
    }

    fn delete(&self, key: &str) -> GitResult<()> {
        match keyring::Entry::new(SERVICE, key).and_then(|e| e.delete_credential()) {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(GitError::Failed(format!("Credential store: {e}"))),
        }
    }
}

/// In-memory store for tests.
#[derive(Default)]
pub struct MemoryStore(Mutex<HashMap<String, Secret>>);

impl SecretStore for MemoryStore {
    fn get(&self, key: &str) -> Option<Secret> {
        self.0.lock().unwrap().get(key).cloned()
    }
    fn set(&self, key: &str, secret: &Secret) -> GitResult<()> {
        self.0.lock().unwrap().insert(key.into(), secret.clone());
        Ok(())
    }
    fn delete(&self, key: &str) -> GitResult<()> {
        self.0.lock().unwrap().remove(key);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profiles::testutil::home;

    fn conn(host: &str, user: &str) -> Connection {
        Connection {
            id: format!("{host}/{user}"),
            provider: Provider::Github,
            host: host.into(),
            username: user.into(),
            method: Method::Oauth,
            orgs: vec![],
            client_id: None,
            needs_reconnect: false,
            login: None,
            profile: String::new(),
            ssh_key: None,
            base_url: None,
        }
    }

    #[test]
    fn connections_round_trip_through_accounts_json() {
        let dir = home();
        assert!(load(&dir).is_empty(), "missing file means no connections");
        let list = vec![conn("github.com", "me"), conn("gitlab.com", "me2")];
        save(&dir, &list).unwrap();
        assert_eq!(load(&dir), list);
        let raw = std::fs::read_to_string(dir.join("accounts.json")).unwrap();
        assert!(!raw.contains("Token") && !raw.contains("token\""), "no secrets in the file: {raw}");
    }

    #[test]
    fn a_corrupt_accounts_file_is_an_error_not_an_empty_list() {
        let dir = home();
        std::fs::write(dir.join("accounts.json"), "{ not json").unwrap();
        assert!(load_checked(&dir).is_err());
        assert!(load_checked(&home()).unwrap().is_empty(), "a missing file is simply empty");
    }

    #[test]
    fn with_lock_serialises_writers() {
        let dir = home();
        save(&dir, &[]).unwrap();
        let threads: Vec<_> = (0..8)
            .map(|i| {
                let d = dir.clone();
                std::thread::spawn(move || {
                    with_lock(&d, || {
                        let mut list = load_checked(&d).unwrap();
                        std::thread::sleep(std::time::Duration::from_millis(5));
                        list.push(conn("github.com", &format!("u{i}")));
                        save(&d, &list).unwrap();
                    })
                    .unwrap();
                })
            })
            .collect();
        for t in threads {
            t.join().unwrap();
        }
        assert_eq!(load_checked(&dir).unwrap().len(), 8, "no lost updates");
    }

    #[test]
    fn secret_key_is_host_and_username() {
        assert_eq!(secret_key(&conn("gitlab.com", "dev")), "gitlab.com/dev");
    }

    #[test]
    fn memory_store_set_get_delete() {
        let s = MemoryStore::default();
        let secret = Secret { access_token: "t".into(), refresh_token: Some("r".into()), expires_at: Some(5) };
        assert!(s.get("k").is_none());
        s.set("k", &secret).unwrap();
        assert_eq!(s.get("k"), Some(secret));
        s.delete("k").unwrap();
        assert!(s.get("k").is_none());
    }

    #[test]
    fn provider_and_method_serialise_lowercase() {
        let j = serde_json::to_string(&conn("github.com", "me")).unwrap();
        assert!(j.contains("\"provider\":\"github\"") && j.contains("\"method\":\"oauth\""), "{j}");
    }
}
