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

fn slash_str(p: &Path) -> String {
    crate::platform::slash(p)
}

fn global_id() -> String {
    let home = crate::platform::home_dir();
    slash_str(&crate::profiles::global_config_path(&home))
}

/// Add or replace a connection in its profile and store its secret (when it has one).
/// For a profile other than Default, also record the push username in the profile
/// file so Terminal git in those folders asks for the same account.
fn add(dir: &Path, store: &dyn SecretStore, mut c: Connection, secret: Option<&Secret>, global: &str) -> GitResult<Connection> {
    if c.profile.is_empty() {
        return Err(GitError::Failed("Choose the profile this account belongs to.".into()));
    }
    c.id = format!("{}|{}/{}", c.profile, c.host, c.username);
    c.needs_reconnect = false;
    if let Some(s) = secret {
        store.set(&accounts::secret_key(&c), s)?;
    }
    if c.profile != global && Path::new(&c.profile).is_absolute() {
        crate::profiles::set_account(Path::new(&c.profile), &c.host, &c.username)?;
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
    disconnect_in(&dir(), &Keychain, id)
}

/// Remove a connection; its secret goes too unless another profile still uses it.
fn disconnect_in(d: &Path, store: &dyn SecretStore, id: &str) -> GitResult<()> {
    accounts::with_lock(d, || {
        let mut all = accounts::load_checked(d)?;
        let Some(gone) = all.iter().find(|c| c.id == id).cloned() else { return Ok(()) };
        all.retain(|c| c.id != id);
        let key = accounts::secret_key(&gone);
        let shared = all.iter().any(|c| c.method != Method::Cli && accounts::secret_key(c) == key);
        if gone.method != Method::Cli && !shared {
            store.delete(&key)?;
        }
        accounts::save(d, &all)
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
        profile: String::new(),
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

pub fn device_poll(provider: Provider, host: &str, client_id: &str, device_code: &str, custom: bool, profile: &str) -> GitResult<PollView> {
    Ok(match providers::device_poll(provider, host, client_id, device_code)? {
        DevicePoll::Pending => PollView::Pending,
        DevicePoll::SlowDown => PollView::SlowDown,
        DevicePoll::Denied(m) => PollView::Denied { message: m },
        DevicePoll::Done(secret) => {
            let username = providers::whoami(provider, host, &format!("Bearer {}", secret.access_token))?;
            let mut c = blank(provider, host, Method::Oauth);
            c.username = username;
            c.profile = profile.to_string();
            if custom {
                c.client_id = Some(client_id.to_string());
            }
            PollView::Done { connection: add(&dir(), &Keychain, c, Some(&secret), &global_id())? }
        }
    })
}

// ---------------------------------------------------------------- token

pub fn connect_token(provider: Provider, host: &str, token: &str, login: Option<&str>, orgs: Vec<String>, profile: &str) -> GitResult<Connection> {
    let token = token.trim();
    if token.is_empty() {
        return Err(GitError::Failed("Paste the token first.".into()));
    }
    let mut c = blank(provider, host, Method::Token);
    c.profile = profile.to_string();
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
    add(&dir(), &Keychain, c, Some(&secret), &global_id())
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

/// Accounts `gh auth status` reports as signed in for `host`.
pub fn parse_gh_accounts(status: &str, host: &str) -> Vec<String> {
    let marker = format!("Logged in to {host} account ");
    status
        .lines()
        .filter(|l| !l.contains("Failed to log in"))
        .filter_map(|l| l.split_once(&marker).map(|(_, rest)| rest))
        .filter_map(|rest| rest.split_whitespace().next())
        .map(str::to_string)
        .collect()
}

/// Every account the local CLI is signed in to (gh can hold several; glab: the current one).
pub fn cli_accounts(provider: Provider) -> Vec<String> {
    match provider {
        Provider::Github => {
            let Ok(out) = crate::platform::quiet(&mut Command::new(manage::cli_path("gh")))
                .args(["auth", "status", "--hostname", "github.com"])
                .env("GH_PROMPT_DISABLED", "1")
                .output()
            else {
                return vec![];
            };
            // older gh prints the status on stderr
            let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
            parse_gh_accounts(&text, "github.com")
        }
        _ => cli_status(provider).into_iter().collect(),
    }
}

pub fn connect_cli(provider: Provider, profile: &str, username: &str) -> GitResult<Connection> {
    let name = cli_name(provider)?;
    if !cli_accounts(provider).iter().any(|a| a.eq_ignore_ascii_case(username)) {
        return Err(GitError::Failed(format!("`{name}` is not signed in as {username}. Run `{name} auth login` in Terminal.")));
    }
    let host = if provider == Provider::Github { "github.com" } else { "gitlab.com" };
    let mut c = blank(provider, host, Method::Cli);
    c.username = username.to_string();
    c.profile = profile.to_string();
    add(&dir(), &Keychain, c, None, &global_id())
}

/// Make `username` gh's active account, so Terminal gh follows the profile.
pub fn gh_switch(username: &str) -> GitResult<()> {
    if !cli_accounts(Provider::Github).iter().any(|a| a == username) {
        return Err(GitError::Failed(format!("gh is not signed in as {username}. Run `gh auth login` in Terminal to add it.")));
    }
    run_cli("gh", &["auth", "switch", "--hostname", "github.com", "--user", username]).map(|_| ())
}

// ---------------------------------------------------------------- repos

pub fn repos(id: &str) -> GitResult<Vec<RemoteRepo>> {
    let d = dir();
    let all = accounts::load_checked(&d)?;
    let c = all.iter().find(|c| c.id == id).ok_or_else(|| GitError::Failed("Account not found.".into()))?;
    if c.method == Method::Cli {
        return match c.provider {
            Provider::Github => {
                let token = run_cli("gh", &["auth", "token", "--hostname", "github.com", "--user", &c.username])?;
                let secret = Secret { access_token: token.trim().to_string(), refresh_token: None, expires_at: None };
                providers::list_repos(c, &secret)
            }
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
    use crate::profiles::testutil::{get, home};

    fn conn(profile: &str, user: &str) -> Connection {
        let mut c = blank(Provider::Github, "GitHub.com", Method::Oauth);
        c.username = user.into();
        c.profile = profile.into();
        c
    }
    fn tok(t: &str) -> Secret {
        Secret { access_token: t.into(), refresh_token: None, expires_at: None }
    }

    #[test]
    fn gh_status_lists_every_signed_in_account_for_the_host() {
        let out = "github.com\n  \u{2713} Logged in to github.com account tdjunwei (keyring)\n  - Active account: true\n\n  \u{2713} Logged in to github.com account dev-zenova (keyring)\n  - Active account: false\nghe.corp.com\n  \u{2713} Logged in to ghe.corp.com account someone (keyring)\n  X Failed to log in to github.com account old (keyring)\n";
        assert_eq!(parse_gh_accounts(out, "github.com"), vec!["tdjunwei", "dev-zenova"]);
        assert_eq!(parse_gh_accounts(out, "ghe.corp.com"), vec!["someone"]);
        assert!(parse_gh_accounts("You are not logged into any GitHub hosts.", "github.com").is_empty());
    }

    #[test]
    fn ids_carry_the_profile_and_reconnect_replaces() {
        let d = home();
        let store = MemoryStore::default();
        let global = slash_str(&d.join(".gitconfig"));
        add(&d, &store, conn(&global, "me"), Some(&tok("t1")), &global).unwrap();
        let saved = add(&d, &store, conn(&global, "me"), Some(&tok("t2")), &global).unwrap();
        assert_eq!(saved.id, format!("{global}|github.com/me"));
        assert_eq!(accounts::load(&d).len(), 1, "reconnecting replaces, not duplicates");
        assert_eq!(store.get("github.com/me").unwrap().access_token, "t2");
    }

    #[test]
    fn connecting_writes_the_profiles_push_username_but_not_into_default() {
        let d = home();
        let store = MemoryStore::default();
        let global = d.join(".gitconfig");
        let file = d.join(".gitconfig-jesus");
        std::fs::write(&file, "").unwrap();
        add(&d, &store, conn(&slash_str(&file), "jesuswork95"), Some(&tok("t")), &slash_str(&global)).unwrap();
        assert_eq!(get(&file, "credential.https://github.com.username").as_deref(), Some("jesuswork95"));

        add(&d, &store, conn(&slash_str(&global), "me"), Some(&tok("t")), &slash_str(&global)).unwrap();
        assert_eq!(get(&global, "credential.https://github.com.username"), None, "Default stays read-only");
    }

    #[test]
    fn disconnect_keeps_a_secret_another_profile_still_uses() {
        let d = home();
        let store = MemoryStore::default();
        let g = slash_str(&d.join(".gitconfig"));
        let a = add(&d, &store, conn("~/.gitconfig-a", "me"), Some(&tok("t")), &g).unwrap();
        let b = add(&d, &store, conn("~/.gitconfig-b", "me"), Some(&tok("t")), &g).unwrap();
        disconnect_in(&d, &store, &a.id).unwrap();
        assert!(store.get("github.com/me").is_some(), "profile b still uses it");
        disconnect_in(&d, &store, &b.id).unwrap();
        assert!(store.get("github.com/me").is_none());
        assert!(accounts::load(&d).is_empty());
    }
}
