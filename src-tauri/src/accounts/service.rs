//! Account operations the app performs (connect, disconnect, list repos).

use std::path::Path;
use std::process::Command;

use serde::Serialize;

use crate::accounts::helper::{self, Reply};
use crate::accounts::providers::{self, DevicePoll, OauthRefresher};
use crate::accounts::{self, Connection, Keychain, Method, Provider, Secret, SecretStore};
use crate::git::{GitError, GitResult};
use crate::manage::{self, RemoteRepo};

fn dir() -> std::path::PathBuf {
    accounts::default_dir()
}

pub fn list() -> Vec<Connection> {
    accounts::load(&dir())
}

/// Add or replace a connection and store its secret (when it has one).
fn add(dir: &Path, store: &dyn SecretStore, mut c: Connection, secret: Option<&Secret>) -> GitResult<Connection> {
    c.id = format!("{}/{}", c.host, c.username);
    c.needs_reconnect = false;
    if let Some(s) = secret {
        store.set(&accounts::secret_key(&c), s)?;
    }
    accounts::with_lock(dir, || {
        let mut all = accounts::load_checked(dir)?;
        all.retain(|x| x.id != c.id);
        all.push(c.clone());
        all.sort_by(|a, b| a.id.cmp(&b.id));
        accounts::save(dir, &all)
    })??;
    Ok(c)
}

pub fn disconnect(id: &str) -> GitResult<()> {
    let d = dir();
    accounts::with_lock(&d, || {
        let mut all = accounts::load_checked(&d)?;
        if let Some(c) = all.iter().find(|c| c.id == id) {
            if c.method != Method::Cli {
                Keychain.delete(&accounts::secret_key(c))?;
            }
        }
        all.retain(|c| c.id != id);
        accounts::save(&d, &all)
    })?
}

fn blank(provider: Provider, host: &str, method: Method) -> Connection {
    Connection {
        id: String::new(),
        provider,
        host: host.to_lowercase(),
        username: String::new(),
        method,
        orgs: vec![],
        client_id: None,
        needs_reconnect: false,
        login: None,
    }
}

// ---------------------------------------------------------------- browser (device flow)

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceStartView {
    #[serde(flatten)]
    pub start: providers::DeviceStart,
    pub client_id: String,
}

pub fn device_start(provider: Provider, host: &str, custom_client_id: Option<&str>) -> GitResult<DeviceStartView> {
    let client_id = providers::client_id_for(provider, host, custom_client_id).ok_or_else(|| {
        GitError::Failed("Browser sign-in needs an OAuth application on this server. Enter its client ID, or use a token.".into())
    })?;
    let start = providers::device_start(provider, host, &client_id)?;
    Ok(DeviceStartView { start, client_id })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase", tag = "status")]
pub enum PollView {
    Pending,
    SlowDown,
    Done { connection: Connection },
    Denied { message: String },
}

pub fn device_poll(provider: Provider, host: &str, client_id: &str, device_code: &str, custom: bool) -> GitResult<PollView> {
    Ok(match providers::device_poll(provider, host, client_id, device_code)? {
        DevicePoll::Pending => PollView::Pending,
        DevicePoll::SlowDown => PollView::SlowDown,
        DevicePoll::Denied(m) => PollView::Denied { message: m },
        DevicePoll::Done(secret) => {
            let username = providers::whoami(provider, host, &format!("Bearer {}", secret.access_token))?;
            let mut c = blank(provider, host, Method::Oauth);
            c.username = username;
            if custom {
                c.client_id = Some(client_id.to_string());
            }
            PollView::Done { connection: add(&dir(), &Keychain, c, Some(&secret))? }
        }
    })
}

// ---------------------------------------------------------------- token

pub fn connect_token(provider: Provider, host: &str, token: &str, login: Option<&str>, orgs: Vec<String>) -> GitResult<Connection> {
    let token = token.trim();
    if token.is_empty() {
        return Err(GitError::Failed("Paste the token first.".into()));
    }
    let mut c = blank(provider, host, Method::Token);
    c.login = login.map(|l| l.trim().to_string()).filter(|l| !l.is_empty());
    c.orgs = orgs.into_iter().map(|o| o.trim().to_string()).filter(|o| !o.is_empty()).collect();
    if provider == Provider::Bitbucket && c.login.is_none() {
        return Err(GitError::Failed("Bitbucket API tokens sign in with your Atlassian account email.".into()));
    }
    if provider == Provider::Azure && c.orgs.is_empty() {
        return Err(GitError::Failed("Add at least one Azure DevOps organization.".into()));
    }
    let secret = Secret { access_token: token.to_string(), refresh_token: None, expires_at: None };
    c.username = providers::whoami(provider, &c.host, &providers::auth_header(&c, &secret))?;
    add(&dir(), &Keychain, c, Some(&secret))
}

// ---------------------------------------------------------------- local CLI

fn cli_name(provider: Provider) -> GitResult<&'static str> {
    match provider {
        Provider::Github => Ok("gh"),
        Provider::Gitlab => Ok("glab"),
        _ => Err(GitError::Failed("No official CLI for this service.".into())),
    }
}

fn run_cli(name: &str, args: &[&str]) -> GitResult<String> {
    let out = crate::platform::quiet(&mut Command::new(manage::cli_path(name))).args(args).env("GH_PROMPT_DISABLED", "1").output().map_err(|_| {
        GitError::Failed(format!("`{name}` is not installed. Install it, then run `{name} auth login` in Terminal."))
    })?;
    if !out.status.success() {
        return Err(GitError::Failed(format!(
            "{name}: {}\nRun `{name} auth login` in Terminal if you are not signed in.",
            String::from_utf8_lossy(&out.stderr).trim()
        )));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// The account the local CLI is signed in as, if any.
pub fn cli_status(provider: Provider) -> Option<String> {
    let name = cli_name(provider).ok()?;
    let out = match provider {
        Provider::Github => run_cli(name, &["api", "user", "--jq", ".login"]).ok()?,
        _ => {
            let v: serde_json::Value = serde_json::from_str(&run_cli(name, &["api", "user"]).ok()?).ok()?;
            v.get("username")?.as_str()?.to_string()
        }
    };
    let login = out.trim().to_string();
    (!login.is_empty()).then_some(login)
}

pub fn connect_cli(provider: Provider) -> GitResult<Connection> {
    let username = cli_status(provider)
        .ok_or_else(|| GitError::Failed(format!("`{}` is not signed in. Run `{} auth login` in Terminal.", cli_name(provider).unwrap_or("cli"), cli_name(provider).unwrap_or("cli"))))?;
    let host = if provider == Provider::Github { "github.com" } else { "gitlab.com" };
    let mut c = blank(provider, host, Method::Cli);
    c.username = username;
    add(&dir(), &Keychain, c, None)
}

// ---------------------------------------------------------------- repos

pub fn repos(id: &str) -> GitResult<Vec<RemoteRepo>> {
    let d = dir();
    let all = accounts::load_checked(&d)?;
    let c = all.iter().find(|c| c.id == id).ok_or_else(|| GitError::Failed("Account not found.".into()))?;
    if c.method == Method::Cli {
        return match c.provider {
            Provider::Github => Ok(manage::github_repos()?.repos),
            _ => {
                let raw = run_cli("glab", &["api", "--paginate", "projects?membership=true&per_page=100&order_by=last_activity_at"])?;
                // --paginate prints one JSON array per page
                let mut out = vec![];
                for part in raw.replace("][", "]\n[").lines() {
                    if let Ok(v) = serde_json::from_str::<serde_json::Value>(part) {
                        out.extend(providers::parse_gitlab_projects(&v));
                    }
                }
                Ok(out)
            }
        };
    }
    let c = c.clone();
    // refresh under the same OS lock the credential helper uses
    let secret = accounts::with_lock(&d, || -> GitResult<Secret> {
        let mut all = accounts::load_checked(&d)?;
        let Some(cur) = all.iter().find(|x| x.id == c.id).cloned() else {
            return Err(GitError::Failed("Account not found.".into()));
        };
        match helper::fresh_secret(&cur, &Keychain, &OauthRefresher, helper::now()) {
            Ok(secret) => Ok(secret),
            Err(Reply::Reconnect(_)) => {
                if let Some(x) = all.iter_mut().find(|x| x.id == c.id) {
                    x.needs_reconnect = true;
                }
                accounts::save(&d, &all)?;
                Err(GitError::Failed("This sign-in expired. Reconnect the account in Settings → Accounts.".into()))
            }
            Err(_) => Err(GitError::Failed("No saved credentials for this account. Reconnect it in Settings → Accounts.".into())),
        }
    })??;
    providers::list_repos(&c, &secret)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::accounts::MemoryStore;
    use crate::profiles::testutil::home;

    #[test]
    fn add_replaces_same_account_and_stores_secret() {
        let d = home();
        let store = MemoryStore::default();
        let mut c = blank(Provider::Github, "GitHub.com", Method::Oauth);
        c.username = "me".into();
        let s = Secret { access_token: "t1".into(), refresh_token: None, expires_at: None };
        add(&d, &store, c.clone(), Some(&s)).unwrap();
        let s2 = Secret { access_token: "t2".into(), refresh_token: None, expires_at: None };
        let saved = add(&d, &store, c, Some(&s2)).unwrap();
        assert_eq!(saved.id, "github.com/me");
        assert_eq!(accounts::load(&d).len(), 1, "reconnecting replaces, not duplicates");
        assert_eq!(store.get("github.com/me").unwrap().access_token, "t2");
    }
}
