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

/// The connections, after moving ones saved before accounts belonged to
/// profiles into Default.
pub fn list() -> Vec<Connection> {
    let d = dir();
    let g = global_id();
    let _ = accounts::with_lock(&d, || -> GitResult<()> {
        let mut all = accounts::load_checked(&d)?;
        if migrate_legacy(&mut all, &g) {
            accounts::save(&d, &all)?;
        }
        Ok(())
    });
    accounts::load(&d)
}

/// Give connections without a profile to Default (the global config); drop
/// one when Default already has the same account. True when anything changed.
pub fn migrate_legacy(list: &mut Vec<Connection>, global: &str) -> bool {
    if list.iter().all(|c| !c.profile.is_empty()) {
        return false;
    }
    let mut out: Vec<Connection> = list.iter().filter(|c| !c.profile.is_empty()).cloned().collect();
    for mut c in list.iter().filter(|c| c.profile.is_empty()).cloned() {
        c.profile = global.to_string();
        c.id = format!("{global}|{}/{}", c.host, c.username);
        if !out.iter().any(|x| x.id == c.id) {
            out.push(c);
        }
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    *list = out;
    true
}

/// The profile id must be one of the user's profiles.
fn known_profile(profile: &str) -> GitResult<()> {
    let home = crate::platform::home_dir();
    let all = crate::profiles::list(&crate::profiles::global_config_path(&home), &home)?;
    if all.iter().any(|p| p.id == profile) {
        Ok(())
    } else {
        Err(GitError::Failed("That profile no longer exists. Reopen Settings → Profiles.".into()))
    }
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
    // name it as the profile's push account only when the profile has none for this host,
    // so connecting a second account never silently changes which one pushes
    if c.profile != global && Path::new(&c.profile).is_absolute() {
        let file = Path::new(&c.profile);
        let has = crate::profiles::accounts_in(file)?.iter().any(|a| a.host.eq_ignore_ascii_case(&c.host));
        if !has {
            crate::profiles::set_account(file, &c.host, &c.username)?;
        }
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

fn default_host(provider: Provider) -> &'static str {
    match provider {
        Provider::Github => "github.com",
        Provider::Gitlab => "gitlab.com",
        Provider::Bitbucket => "bitbucket.org",
        Provider::Azure => "dev.azure.com",
        Provider::Jira => "",
    }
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
        ssh_key: None,
        base_url: None,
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
            known_profile(profile)?;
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
    known_profile(profile)?;
    let host = if host.trim().is_empty() { default_host(provider) } else { host.trim() };
    let mut c = blank(provider, host, Method::Token);
    if provider == Provider::Jira {
        let (name, root) = providers::parse_server(host)
            .ok_or_else(|| GitError::Failed("Enter your Jira site, e.g. yourcompany.atlassian.net or https://jira.example.com.".into()))?;
        c.host = name;
        c.base_url = Some(root);
    } else if provider == Provider::Bitbucket && !host.eq_ignore_ascii_case("bitbucket.org") {
        let (name, root) = providers::parse_server(host).ok_or_else(|| GitError::Failed("Enter the server as git.example.com or https://git.example.com:7990/context.".into()))?;
        c.host = name;
        c.base_url = Some(root);
    }
    c.profile = profile.to_string();
    c.login = login.map(|l| l.trim().to_string()).filter(|l| !l.is_empty());
    c.orgs = orgs.into_iter().map(|o| o.trim().to_string()).filter(|o| !o.is_empty()).collect();
    if provider == Provider::Bitbucket && c.host == "bitbucket.org" && c.login.is_none() {
        return Err(GitError::Failed("Bitbucket API tokens sign in with your Atlassian account email.".into()));
    }
    if provider == Provider::Jira && providers::is_jira_cloud(&c) && c.login.is_none() {
        return Err(GitError::Failed("Jira Cloud API tokens sign in with your Atlassian account email.".into()));
    }
    if provider == Provider::Azure && c.orgs.is_empty() {
        return Err(GitError::Failed("Add at least one Azure DevOps organization.".into()));
    }
    let secret = Secret { access_token: token.to_string(), refresh_token: None, expires_at: None };
    let who = if providers::is_bitbucket_server(&c) || provider == Provider::Jira { providers::server_root(&c) } else { c.host.clone() };
    c.username = providers::whoami(provider, &who, &providers::auth_header(&c, &secret))?;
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
    known_profile(profile)?;
    let name = cli_name(provider)?;
    let Some(username) = cli_accounts(provider).into_iter().find(|a| a.eq_ignore_ascii_case(username)) else {
        return Err(GitError::Failed(format!("`{name}` is not signed in as {username}. Run `{name} auth login` in Terminal.")));
    };
    let host = if provider == Provider::Github { "github.com" } else { "gitlab.com" };
    let mut c = blank(provider, host, Method::Cli);
    c.username = username;
    c.profile = profile.to_string();
    add(&dir(), &Keychain, c, None, &global_id())
}

/// Make `username` gh's active account, so Terminal gh follows the profile.
pub fn gh_switch(username: &str) -> GitResult<()> {
    if !cli_accounts(Provider::Github).iter().any(|a| a.eq_ignore_ascii_case(username)) {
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
    let secret = secret_for(&d, &c)?;
    providers::list_repos(&c, &secret)
}

/// A connection's current secret: the stored token (refreshed under the same
/// OS lock the credential helper uses), or gh's token for a gh account.
fn secret_for(d: &Path, c: &Connection) -> GitResult<Secret> {
    if c.method == Method::Cli {
        if c.provider != Provider::Github {
            return Err(GitError::Failed("Not available for glab accounts.".into()));
        }
        let token = run_cli("gh", &["auth", "token", "--hostname", &c.host, "--user", &c.username])?;
        return Ok(Secret { access_token: token.trim().to_string(), refresh_token: None, expires_at: None });
    }
    let secret = accounts::with_lock(d, || -> GitResult<Secret> {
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
    Ok(secret)
}

// ---------------------------------------------------------------- SSH keys

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SshInfo {
    pub key: Option<String>,
    pub fingerprint: Option<String>,
    pub public_key: Option<String>,
    /// Terminal git in this profile's folders uses the key too.
    pub terminal: bool,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AddKey {
    pub added: bool,
    pub message: String,
    /// Where to paste the key by hand when RepoDeck couldn't add it.
    pub manual_url: String,
    pub public_key: String,
}

fn find_conn(d: &Path, id: &str) -> GitResult<Connection> {
    accounts::load_checked(d)?.into_iter().find(|c| c.id == id).ok_or_else(|| GitError::Failed("Account not found.".into()))
}

fn profile_file(c: &Connection) -> Option<std::path::PathBuf> {
    let p = Path::new(&c.profile);
    (c.profile != global_id() && p.is_absolute()).then(|| p.to_path_buf())
}

pub fn ssh_info(id: &str) -> GitResult<SshInfo> {
    let c = find_conn(&dir(), id)?;
    let Some(key) = c.ssh_key.clone() else { return Ok(SshInfo { key: None, fingerprint: None, public_key: None, terminal: false }) };
    let kp = Path::new(&key);
    let terminal = profile_file(&c)
        .and_then(|f| crate::profiles::file_get(&f, "core.sshCommand").ok().flatten())
        .is_some_and(|v| v == crate::ssh::ssh_command(&key));
    Ok(SshInfo { fingerprint: crate::ssh::fingerprint(kp).ok(), public_key: crate::ssh::public_key(kp).ok(), key: Some(key), terminal })
}

/// Use a key for this account: a new one (`existing` None) or the private key
/// at `existing`. `terminal`: also for Terminal git in the profile's folders.
pub fn ssh_use(id: &str, existing: Option<&str>, title: &str, terminal: bool) -> GitResult<SshInfo> {
    let d = dir();
    let c = find_conn(&d, id)?;
    let key = match existing {
        Some(p) => {
            let p = p.strip_suffix(".pub").unwrap_or(p);
            crate::ssh::public_key(Path::new(p))?; // readable, no passphrase
            p.to_string()
        }
        None => crate::platform::slash(&crate::ssh::generate(&c.host, &c.username, title)?),
    };
    if let Some(f) = profile_file(&c) {
        if let Some(old) = &c.ssh_key {
            crate::ssh::clear_terminal_key(&f, old)?;
        }
        if terminal {
            crate::ssh::set_terminal_key(&f, &key)?;
        }
    }
    accounts::with_lock(&d, || -> GitResult<()> {
        let mut all = accounts::load_checked(&d)?;
        // the same account in other profiles shares the key
        for x in all.iter_mut().filter(|x| x.host == c.host && x.username == c.username) {
            x.ssh_key = Some(key.clone());
        }
        accounts::save(&d, &all)
    })??;
    ssh_info(id)
}

pub fn ssh_remove(id: &str) -> GitResult<()> {
    let d = dir();
    let c = find_conn(&d, id)?;
    if let (Some(f), Some(k)) = (profile_file(&c), &c.ssh_key) {
        crate::ssh::clear_terminal_key(&f, k)?;
    }
    accounts::with_lock(&d, || -> GitResult<()> {
        let mut all = accounts::load_checked(&d)?;
        if let Some(x) = all.iter_mut().find(|x| x.id == id) {
            x.ssh_key = None;
        }
        accounts::save(&d, &all)
    })?
}

/// Add the account's public key on GitHub / GitLab. When the sign-in can't
/// (gh's token, a GitLab token without `api`), say where to paste it instead.
pub fn ssh_add_to_account(id: &str, title: &str) -> GitResult<AddKey> {
    let d = dir();
    let c = find_conn(&d, id)?;
    let key = c.ssh_key.clone().ok_or_else(|| GitError::Failed("Set up an SSH key first.".into()))?;
    let public = crate::ssh::public_key(Path::new(&key))?;
    let provider = match c.provider {
        Provider::Github => "github",
        Provider::Gitlab => "gitlab",
        _ => return Err(GitError::Failed("Adding keys works for GitHub and GitLab.".into())),
    };
    let manual = crate::ssh::manual_url(provider, &c.host);
    let title = if title.trim().is_empty() { format!("RepoDeck ({})", c.username) } else { title.trim().to_string() };
    let url = match c.provider {
        Provider::Github => format!("{}/user/keys", providers::github_api(&c.host)),
        _ => format!("https://{}/api/v4/user/keys", c.host),
    };
    let fallback = |why: String| AddKey { added: false, message: why, manual_url: manual.clone(), public_key: public.clone() };
    let secret = match secret_for(&d, &c) {
        Ok(s) => s,
        Err(e) => return Ok(fallback(e.to_string())),
    };
    let auth = providers::auth_header(&c, &secret);
    let (st, v) = providers::send_json("POST", &url, &auth, &serde_json::json!({ "title": title, "key": public }))?;
    let msg = v.pointer("/message").or_else(|| v.pointer("/errors/0/message")).and_then(|m| m.as_str()).unwrap_or_default().to_lowercase();
    let taken = msg.contains("already") || v.to_string().to_lowercase().contains("has already been taken");
    Ok(match st {
        200..=299 => AddKey { added: true, message: format!("Added to {} as \"{title}\".", c.username), manual_url: manual, public_key: public },
        _ if taken => AddKey { added: true, message: "This key is already on the account.".into(), manual_url: manual, public_key: public },
        401 | 403 | 404 => fallback(format!(
            "{}'s sign-in may not add SSH keys. The public key is copied: paste it on the page that opened.",
            c.username
        )),
        _ => fallback(format!("The server answered {st}. Paste the key by hand instead.")),
    })
}

/// The Authorization header and "owner/name" for a GitHub repo, with the
/// account of the repo's own profile.
/// A GitHub repo (github.com or GitHub Enterprise Server) and how to call its API.
pub struct GithubRepo {
    pub auth: String,
    pub slug: String,
    /// e.g. https://api.github.com/repos/owner/name
    pub base: String,
}

/// The repo's origin on a GitHub host, with the account of the repo's own profile.
pub fn github_for_repo(repo: &str) -> GitResult<GithubRepo> {
    let url = crate::git::run(repo, &["remote", "get-url", "origin"]).unwrap_or_default();
    let (host, slug) = providers::repo_target(&url).ok_or_else(|| GitError::Failed("This repo has no origin RepoDeck understands.".into()))?;
    let profile = crate::status::account_profile(repo)
        .ok_or_else(|| GitError::Failed("This repo has no commit identity, so RepoDeck can't tell its profile.".into()))?;
    let d = dir();
    let list: Vec<Connection> = accounts::load(&d).into_iter().filter(|c| c.provider == Provider::Github).collect();
    let c = helper::choose_for_profile(&list, &profile, &host, &slug, None).cloned().ok_or_else(|| {
        GitError::Failed(format!("Connect a GitHub account for {host} to this repo's profile (Settings → Profiles) to use pull requests."))
    })?;
    let secret = secret_for(&d, &c)?;
    Ok(GithubRepo { auth: providers::auth_header(&c, &secret), base: format!("{}/repos/{slug}", providers::github_api(&host)), slug })
}

/// The repo's origin as the account store sees it: (host, path).
fn origin_target(repo: &str) -> Option<(String, String)> {
    let url = crate::git::run(repo, &["remote", "get-url", "origin"]).ok()?;
    let (host, path) = crate::git::remote_host_path(url.trim()).or_else(|| crate::ssh::ssh_host_path(url.trim()))?;
    Some(crate::pulls::normalize_remote(&host, &path))
}

/// The connection of the repo's own profile for the repo's host, any provider.
fn connection_for_repo(repo: &str) -> GitResult<(Connection, String)> {
    let (host, path) = origin_target(repo).ok_or_else(|| GitError::Failed("This repo has no origin RepoDeck understands.".into()))?;
    let profile = crate::status::account_profile(repo)
        .ok_or_else(|| GitError::Failed("This repo has no commit identity, so RepoDeck can't tell its profile.".into()))?;
    let list = accounts::load(&dir());
    let c = helper::choose_for_profile(&list, &profile, &host, &path, None).cloned().ok_or_else(|| {
        let site = crate::pulls::Kind::guess(&host).site();
        GitError::Failed(format!("Connect a {} account for {host} to this repo's profile (Settings → Profiles) to use {}s.", site.name, site.noun))
    })?;
    Ok((c, path))
}

/// How to reach the API of the repo's host, with the account of its profile.
pub fn forge_for_repo(repo: &str) -> GitResult<crate::pulls::Ctx> {
    let (c, path) = connection_for_repo(repo)?;
    let kind = crate::pulls::Kind::of(c.provider, &c.host);
    let api = crate::pulls::api_root_for(kind, &c.host, c.base_url.as_deref(), &path)
        .ok_or_else(|| GitError::Failed(format!("RepoDeck doesn't understand this {} remote: {path}", kind.site().name)))?;
    let secret = secret_for(&dir(), &c)?;
    let slug = if kind == crate::pulls::Kind::BitbucketServer { path.trim_start_matches("scm/").to_string() } else { path };
    Ok(crate::pulls::Ctx { kind, auth: providers::auth_header(&c, &secret), api, slug, host: c.host })
}

/// origin as (kind, host, path, Bitbucket Data Center root): from the profile's
/// connection when there is one, else a guess from the host name.
pub fn origin_info(repo: &str) -> Option<(crate::pulls::Kind, String, String, Option<String>)> {
    let (host, path) = origin_target(repo)?;
    if let Ok((c, _)) = connection_for_repo(repo) {
        return Some((crate::pulls::Kind::of(c.provider, &c.host), host, path, c.base_url.clone()));
    }
    Some((crate::pulls::Kind::guess(&host), host, path, None))
}

/// Which kind of host the repo lives on: from its connection, else a guess.
pub fn forge_kind(repo: &str) -> crate::pulls::Kind {
    if let Ok((c, _)) = connection_for_repo(repo) {
        return crate::pulls::Kind::of(c.provider, &c.host);
    }
    origin_target(repo).map(|(h, _)| crate::pulls::Kind::guess(&h)).unwrap_or(crate::pulls::Kind::Github)
}

/// A Jira site and how to call it.
pub struct JiraSite {
    /// "https://acme.atlassian.net" or a Data Center URL with its context path.
    pub root: String,
    pub auth: String,
    pub cloud: bool,
}

/// The Jira accounts of the repo's own profile (none: the repo has no Jira).
pub fn jira_for_repo(repo: &str) -> GitResult<Vec<JiraSite>> {
    let Some(profile) = crate::status::account_profile(repo) else { return Ok(vec![]) };
    let d = dir();
    let list: Vec<Connection> = accounts::load(&d).into_iter().filter(|c| c.provider == Provider::Jira && c.profile == profile && !c.needs_reconnect).collect();
    list.iter()
        .map(|c| {
            let secret = secret_for(&d, c)?;
            Ok(JiraSite { root: providers::server_root(c), auth: providers::auth_header(c, &secret), cloud: providers::is_jira_cloud(c) })
        })
        .collect()
}

/// email -> picture for a GitHub repo's recent commit authors, asked with the
/// account of the repo's own profile. Empty when there is none.
pub fn commit_avatars(repo: &str) -> GitResult<std::collections::HashMap<String, String>> {
    let url = crate::git::run(repo, &["remote", "get-url", "origin"]).unwrap_or_default();
    let Some((host, slug)) = providers::repo_target(&url) else { return Ok(Default::default()) };
    let Some(profile) = crate::status::account_profile(repo) else { return Ok(Default::default()) };
    let d = dir();
    let list: Vec<Connection> = accounts::load(&d).into_iter().filter(|c| c.provider == Provider::Github).collect();
    let Some(c) = helper::choose_for_profile(&list, &profile, &host, &slug, None).cloned() else {
        return Ok(Default::default());
    };
    let secret = secret_for(&d, &c)?;
    let branch = crate::git::run(repo, &["rev-parse", "--abbrev-ref", "HEAD"]).ok().map(|b| b.trim().to_string());
    providers::commit_avatars(&c, &secret, &slug, branch.as_deref())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::accounts::MemoryStore;
    use crate::profiles::testutil::{get, home};

    #[test]
    fn the_page_gets_the_sign_in_status_names_it_compares() {
        let name = |v: PollView| serde_json::to_value(v).unwrap()["status"].as_str().unwrap().to_string();
        assert_eq!(name(PollView::Pending), "pending");
        assert_eq!(name(PollView::SlowDown), "slowDown");
        assert_eq!(name(PollView::Done { connection: conn("p", "me") }), "done");
        assert_eq!(serde_json::to_value(PollView::Denied { message: "no".into() }).unwrap(), serde_json::json!({ "status": "denied", "message": "no" }));
    }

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
    fn legacy_connections_without_a_profile_move_to_default() {
        let mut old = conn("", "tdjunwei");
        old.id = "github.com/tdjunwei".into();
        let mut dup_old = conn("", "dev-zenova");
        dup_old.id = "github.com/dev-zenova".into();
        let mut existing = conn("/h/.gitconfig", "dev-zenova");
        existing.id = "/h/.gitconfig|github.com/dev-zenova".into();
        let mut list = vec![old, dup_old, existing, conn("/h/.gitconfig-j", "j")];
        assert!(migrate_legacy(&mut list, "/h/.gitconfig"));
        let ids: Vec<&str> = list.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids.len(), 3, "duplicate dropped: {ids:?}");
        assert!(ids.contains(&"/h/.gitconfig|github.com/tdjunwei"));
        assert!(list.iter().all(|c| !c.profile.is_empty()));
        assert!(!migrate_legacy(&mut list, "/h/.gitconfig"), "nothing left to move");
    }

    #[test]
    fn a_second_account_does_not_take_over_the_profiles_push_username() {
        let d = home();
        let store = MemoryStore::default();
        let g = slash_str(&d.join(".gitconfig"));
        let file = d.join(".gitconfig-j");
        std::fs::write(&file, "").unwrap();
        let p = slash_str(&file);
        add(&d, &store, conn(&p, "first"), Some(&tok("t")), &g).unwrap();
        add(&d, &store, conn(&p, "second"), Some(&tok("t")), &g).unwrap();
        assert_eq!(get(&file, "credential.https://github.com.username").as_deref(), Some("first"));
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
