//! `repo-deck credential <op>`: the git credential helper RepoDeck puts in
//! front of the user's own helpers for its network commands.

use std::io::{Read, Write};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::accounts::{self, Connection, Keychain, Method, Provider, Secret, SecretStore};
use crate::git::GitResult;

/// The fields of a git credential request that matter here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub protocol: String,
    pub host: String,
    pub username: Option<String>,
    pub path: Option<String>,
}

pub fn parse_request(input: &str) -> Request {
    let mut r = Request { protocol: String::new(), host: String::new(), username: None, path: None };
    for line in input.lines() {
        let Some((k, v)) = line.split_once('=') else { continue };
        match k {
            "protocol" => r.protocol = v.to_string(),
            "host" => r.host = v.to_lowercase(),
            "username" if !v.is_empty() => r.username = Some(v.to_string()),
            "path" if !v.is_empty() => r.path = Some(v.to_string()),
            _ => {}
        }
    }
    r
}

/// Which connection answers this request, by the rules in the design:
/// git's username (the profile sets it) → Azure organization → the only one.
/// Two or more candidates without a decisive hint: none, never a guess.
pub fn choose<'a>(list: &'a [Connection], r: &Request) -> Option<&'a Connection> {
    // decide among *all* accounts for the host, then refuse one that must reconnect;
    // a flagged account must never turn another one into "the only one"
    let picked = pick(list, r)?;
    (!picked.needs_reconnect).then_some(picked)
}

/// The account RepoDeck uses for a repo: the one its profile (the config file
/// git's includeIf gives it) connected for this host. None when the profile has
/// none, or several and the profile's push username does not name one.
pub fn choose_for_profile<'a>(
    list: &'a [Connection],
    profile: &str,
    host: &str,
    path: &str,
    username: Option<&str>,
) -> Option<&'a Connection> {
    let own: Vec<Connection> = list.iter().filter(|c| c.profile == profile).cloned().collect();
    let req = Request { protocol: "https".into(), host: host.into(), username: username.map(str::to_string), path: Some(path.into()) };
    let id = choose(&own, &req)?.id.clone();
    list.iter().find(|c| c.id == id)
}

fn pick<'a>(list: &'a [Connection], r: &Request) -> Option<&'a Connection> {
    // Jira accounts never answer for git
    let mut cands: Vec<&Connection> =
        list.iter().filter(|c| c.provider != Provider::Jira && c.host.eq_ignore_ascii_case(&r.host)).collect();

    if r.host == "dev.azure.com" {
        if let Some(org) = r.path.as_deref().and_then(|p| p.split('/').next()) {
            cands.retain(|c| c.orgs.is_empty() || c.orgs.iter().any(|o| o.eq_ignore_ascii_case(org)));
        }
        if cands.len() == 1 {
            return cands.pop();
        }
        let u = r.username.as_deref()?;
        return cands.into_iter().find(|c| c.username.eq_ignore_ascii_case(u));
    }

    if let Some(u) = r.username.as_deref() {
        return cands.into_iter().find(|c| c.username.eq_ignore_ascii_case(u));
    }
    if cands.len() == 1 { cands.pop() } else { None }
}

/// The username to send alongside the token.
pub fn wire_username(c: &Connection) -> String {
    match (c.provider, c.method) {
        (Provider::Github, _) => "x-access-token".into(),
        (Provider::Gitlab, Method::Oauth) => "oauth2".into(),
        (Provider::Bitbucket, _) if c.host.eq_ignore_ascii_case("bitbucket.org") => "x-bitbucket-api-token-auth".into(),
        _ => c.username.clone(),
    }
}

pub trait Refresher {
    fn refresh(&self, c: &Connection, s: &Secret) -> GitResult<Secret>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reply {
    Nothing,
    Credentials { username: String, password: String },
    DelegateCli(Provider),
    /// The connection with this id could not be refreshed.
    Reconnect(String),
}

/// Seconds before expiry at which a token counts as expired.
const EARLY: i64 = 60;

/// Answer for exactly the connection RepoDeck named (`--account <id>`) when it
/// ran git; nothing for any other request.
pub fn answer(
    list: &[Connection],
    store: &dyn SecretStore,
    refresher: &dyn Refresher,
    account: Option<&str>,
    r: &Request,
    now: i64,
) -> Reply {
    let Some(id) = account else { return Reply::Nothing };
    let Some(c) = list.iter().find(|c| c.id == id && c.host.eq_ignore_ascii_case(&r.host) && !c.needs_reconnect) else {
        return Reply::Nothing;
    };
    if r.protocol != "https" && !c.allows_http() {
        return Reply::Nothing; // a token must not cross the network in the clear
    }
    if c.method == Method::Cli {
        return Reply::DelegateCli(c.provider);
    }
    match fresh_secret(c, store, refresher, now) {
        Ok(secret) => Reply::Credentials { username: wire_username(c), password: secret.access_token },
        Err(reply) => reply,
    }
}

/// The connection's secret, refreshed first when it is about to expire.
/// Err carries what to tell git: Nothing (no secret) or Reconnect.
pub fn fresh_secret(c: &Connection, store: &dyn SecretStore, refresher: &dyn Refresher, now: i64) -> Result<Secret, Reply> {
    let key = accounts::secret_key(c);
    let secret = store.get(&key).ok_or(Reply::Nothing)?;
    match secret.expires_at {
        Some(exp) if exp <= now + EARLY => {
            if secret.refresh_token.is_none() {
                return Err(Reply::Reconnect(c.id.clone()));
            }
            let fresh = refresher.refresh(c, &secret).map_err(|_| Reply::Reconnect(c.id.clone()))?;
            // a refresh rotated the refresh token; if we can't keep it, the old one is dead
            store.set(&key, &fresh).map_err(|_| Reply::Reconnect(c.id.clone()))?;
            Ok(fresh)
        }
        _ => Ok(secret),
    }
}

pub fn format_reply(r: &Reply) -> String {
    match r {
        Reply::Credentials { username, password } => format!("username={username}\npassword={password}\n"),
        _ => String::new(),
    }
}

pub fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// git's request with the chosen account's username, so a multi-account
/// gh / glab answers for that account and not its active one.
pub fn delegated_input(input: &str, username: &str) -> String {
    let mut lines: Vec<&str> = input.lines().filter(|l| !l.is_empty() && !l.starts_with("username=")).collect();
    let user = format!("username={username}");
    lines.push(&user);
    format!("{}\n\n", lines.join("\n"))
}

fn delegate(provider: Provider, op: &str, input: &str, username: &str) -> String {
    let input = delegated_input(input, username);
    let bin = match provider {
        Provider::Github => crate::manage::cli_path("gh"),
        Provider::Gitlab => crate::manage::cli_path("glab"),
        _ => return String::new(),
    };
    let Ok(mut child) = crate::platform::quiet(&mut Command::new(bin))
        .args(["auth", "git-credential", op])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
    else {
        return String::new();
    };
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(input.as_bytes());
        drop(stdin);
    }
    child.wait_with_output().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default()
}

/// The arguments after `credential`: `[--account <id>] <op>`.
pub fn parse_args(rest: &[String]) -> (Option<String>, String) {
    let mut account = None;
    let mut op = String::new();
    let mut it = rest.iter();
    while let Some(a) = it.next() {
        if a == "--account" {
            account = it.next().cloned();
        } else {
            op = a.clone();
        }
    }
    (account, op)
}

/// gh's own token for one of its accounts (it may hold several); it passes
/// straight through to git, which is what `gh auth git-credential` does too.
fn gh_token(host: &str, username: &str) -> Option<String> {
    let out = crate::platform::quiet(&mut Command::new(crate::manage::cli_path("gh")))
        .args(["auth", "token", "--hostname", host, "--user", username])
        .env("GH_PROMPT_DISABLED", "1")
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let t = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (out.status.success() && !t.is_empty()).then_some(t)
}

/// Entry point for `repo-deck credential [--account <id>] <op>`. Only `get`
/// answers; `store` and `erase` are ignored.
pub fn run(args: &[String], refresher: &dyn Refresher) {
    let (account, op) = parse_args(args);
    let mut input = String::new();
    let _ = std::io::stdin().read_to_string(&mut input);
    if op != "get" {
        return;
    }
    let Some(account) = account else { return };
    let dir = accounts::default_dir();
    let req = parse_request(&input);
    let list = accounts::load(&dir);
    let Some(chosen) = list.iter().find(|c| c.id == account) else { return };
    let username = chosen.username.clone();
    let host = chosen.host.clone();
    if std::env::var_os("REPODECK_HELPER_DEBUG").is_some() {
        eprintln!("[helper] host={} account={} method={:?}", req.host, chosen.id, chosen.method);
    }
    // refresh and the needs-reconnect flag happen under the shared OS lock,
    // reading the connections and secret again inside it
    let reply = accounts::with_lock(&dir, || {
        let Ok(mut list) = accounts::load_checked(&dir) else { return Reply::Nothing };
        let reply = answer(&list, &Keychain, refresher, Some(&account), &req, now());
        if let Reply::Reconnect(id) = &reply {
            if let Some(c) = list.iter_mut().find(|c| &c.id == id) {
                c.needs_reconnect = true;
            }
            let _ = accounts::save(&dir, &list);
        }
        reply
    })
    .unwrap_or(Reply::Nothing);
    let out = match &reply {
        Reply::DelegateCli(Provider::Github) => gh_token(&host, &username)
            .map(|t| format_reply(&Reply::Credentials { username: "x-access-token".into(), password: t }))
            .unwrap_or_default(),
        Reply::DelegateCli(p) => delegate(*p, &op, &input, &username),
        r => format_reply(r),
    };
    let _ = std::io::stdout().write_all(out.as_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::accounts::{Connection, MemoryStore, Method, Provider, Secret, SecretStore};
    use crate::git::{GitError, GitResult};

    fn c(provider: Provider, host: &str, user: &str, method: Method) -> Connection {
        Connection {
            id: format!("{host}/{user}"),
            provider,
            host: host.into(),
            username: user.into(),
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

    /// git asks RepoDeck's helper for the first connection's id.
    fn answer_first(list: &[Connection], store: &dyn SecretStore, r: &dyn Refresher, q: &Request, now: i64) -> Reply {
        answer(list, store, r, Some(&list[0].id), q, now)
    }

    #[test]
    fn answers_only_for_the_connection_git_was_told_to_use() {
        // same username in two profiles; the first one (Default) must reconnect
        let mut def = inp("/h/.gitconfig", "tdjunwei");
        def.needs_reconnect = true;
        let mut rev = inp("/h/.gitconfig-revenue", "tdjunwei");
        rev.method = Method::Cli;
        let list = vec![def, rev];
        let store = MemoryStore::default();
        let q = req("github.com", Some("tdjunwei"), None);
        let id = "/h/.gitconfig-revenue|github.com/tdjunwei";
        assert_eq!(answer(&list, &store, &NEVER, Some(id), &q, 0), Reply::DelegateCli(Provider::Github));
        assert_eq!(answer(&list, &store, &NEVER, Some("/h/.gitconfig|github.com/tdjunwei"), &q, 0), Reply::Nothing, "flagged");
        assert_eq!(answer(&list, &store, &NEVER, None, &q, 0), Reply::Nothing, "no account named: never guess");
        assert_eq!(answer(&list, &store, &NEVER, Some(id), &req("gitlab.com", None, None), 0), Reply::Nothing, "other host");
        let plain = Request { protocol: "http".into(), ..q };
        assert_eq!(answer(&list, &store, &NEVER, Some(id), &plain, 0), Reply::Nothing, "plain http");
    }

    #[test]
    fn helper_arguments_carry_the_account_and_end_with_the_operation() {
        let a = |v: &[&str]| parse_args(&v.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(a(&["--account", "/h/p|github.com/me", "get"]), (Some("/h/p|github.com/me".to_string()), "get".to_string()));
        assert_eq!(a(&["get"]), (None, "get".to_string()));
        assert_eq!(a(&[]), (None, String::new()));
    }

    fn req(host: &str, user: Option<&str>, path: Option<&str>) -> Request {
        Request { protocol: "https".into(), host: host.into(), username: user.map(Into::into), path: path.map(Into::into) }
    }

    struct FakeRefresher(Result<Secret, String>);
    impl Refresher for FakeRefresher {
        fn refresh(&self, _: &Connection, _: &Secret) -> GitResult<Secret> {
            self.0.clone().map_err(GitError::Failed)
        }
    }
    const NEVER: FakeRefresher = FakeRefresher(Err(String::new()));

    #[test]
    fn parses_git_credential_request() {
        let r = parse_request("protocol=https\nhost=GitHub.com\nusername=me\npath=org/app.git\n\n");
        assert_eq!(r, req("github.com", Some("me"), Some("org/app.git")));
    }

    #[test]
    fn picks_by_git_username_then_single_connection() {
        let list = vec![
            c(Provider::Github, "github.com", "alice", Method::Oauth),
            c(Provider::Github, "github.com", "bob", Method::Oauth),
            c(Provider::Gitlab, "gitlab.com", "carol", Method::Token),
        ];
        assert_eq!(choose(&list, &req("github.com", Some("bob"), None)).unwrap().username, "bob");
        assert_eq!(choose(&list, &req("gitlab.com", None, None)).unwrap().username, "carol");
        assert!(choose(&list, &req("github.com", None, None)).is_none(), "two accounts, no hint: never guess");
        assert!(choose(&list, &req("github.com", Some("mallory"), None)).is_none());
        assert!(choose(&list, &req("bitbucket.org", None, None)).is_none());
    }

    fn inp(profile: &str, user: &str) -> Connection {
        let mut x = c(Provider::Github, "github.com", user, Method::Oauth);
        x.profile = profile.into();
        x.id = format!("{profile}|github.com/{user}");
        x
    }

    #[test]
    fn the_repos_profile_decides_the_account() {
        let list = vec![inp("/h/.gitconfig", "tdjunwei"), inp("/h/.gitconfig-jesus", "jesuswork95"), inp("/h/.gitconfig-zenova", "dev-zenova")];
        let pick = |p: &str| choose_for_profile(&list, p, "github.com", "org/app.git", None).map(|c| c.username.clone());
        assert_eq!(pick("/h/.gitconfig-jesus").as_deref(), Some("jesuswork95"));
        assert_eq!(pick("/h/.gitconfig").as_deref(), Some("tdjunwei"));
        assert_eq!(pick("/w/repo/.git/config"), None, "repo-local identity: RepoDeck adds nothing");
        assert!(choose_for_profile(&list, "/h/.gitconfig-jesus", "gitlab.com", "a/b", None).is_none());
    }

    #[test]
    fn several_accounts_in_one_profile_need_the_profiles_username() {
        let list = vec![inp("/h/p", "a"), inp("/h/p", "b")];
        assert!(choose_for_profile(&list, "/h/p", "github.com", "x/y", None).is_none(), "never guess");
        assert_eq!(choose_for_profile(&list, "/h/p", "github.com", "x/y", Some("B")).unwrap().username, "b");
        let mut flagged = vec![inp("/h/p", "a")];
        flagged[0].needs_reconnect = true;
        assert!(choose_for_profile(&flagged, "/h/p", "github.com", "x/y", None).is_none());
    }

    #[test]
    fn azure_picks_by_organization_in_path() {
        let mut a = c(Provider::Azure, "dev.azure.com", "me@corp", Method::Token);
        a.orgs = vec!["contoso".into()];
        let mut b = c(Provider::Azure, "dev.azure.com", "me@other", Method::Token);
        b.orgs = vec!["fabrikam".into()];
        let list = vec![a, b];
        let got = choose(&list, &req("dev.azure.com", Some("fabrikam"), Some("fabrikam/proj/_git/app"))).unwrap();
        assert_eq!(got.username, "me@other");
    }

    #[test]
    fn a_reconnect_flag_never_makes_another_account_the_only_one() {
        let mut alice = c(Provider::Github, "github.com", "alice", Method::Oauth);
        alice.needs_reconnect = true;
        let bob = c(Provider::Github, "github.com", "bob", Method::Oauth);
        let list = vec![alice, bob];
        assert!(choose(&list, &req("github.com", None, None)).is_none(), "still ambiguous");
        assert!(choose(&list, &req("github.com", Some("alice"), None)).is_none(), "alice must reconnect");
        assert_eq!(choose(&list, &req("github.com", Some("bob"), None)).unwrap().username, "bob");
    }

    #[test]
    fn delegated_input_names_the_account() {
        let input = "protocol=https\nhost=github.com\n\n";
        assert_eq!(
            delegated_input(input, "alice"),
            "protocol=https\nhost=github.com\nusername=alice\n\n"
        );
        let with_user = "protocol=https\nhost=github.com\nusername=x\n\n";
        assert_eq!(delegated_input(with_user, "alice"), "protocol=https\nhost=github.com\nusername=alice\n\n");
    }

    struct BrokenStore(MemoryStore);
    impl SecretStore for BrokenStore {
        fn get(&self, k: &str) -> Option<Secret> { self.0.get(k) }
        fn set(&self, _: &str, _: &Secret) -> GitResult<()> { Err(GitError::Failed("keychain locked".into())) }
        fn delete(&self, _: &str) -> GitResult<()> { Ok(()) }
    }

    #[test]
    fn refreshed_token_that_cannot_be_saved_asks_for_reconnect() {
        let list = vec![c(Provider::Gitlab, "gitlab.com", "carol", Method::Oauth)];
        let inner = MemoryStore::default();
        inner.set("gitlab.com/carol", &Secret { access_token: "old".into(), refresh_token: Some("r1".into()), expires_at: Some(10) }).unwrap();
        let fresh = Secret { access_token: "new".into(), refresh_token: Some("r2".into()), expires_at: Some(9000) };
        let reply = answer_first(&list, &BrokenStore(inner), &FakeRefresher(Ok(fresh)), &req("gitlab.com", None, None), 100);
        assert_eq!(reply, Reply::Reconnect("gitlab.com/carol".into()), "rotated refresh token would be lost");
    }

    #[test]
    fn connections_needing_reconnect_are_skipped() {
        let mut a = c(Provider::Github, "github.com", "alice", Method::Oauth);
        a.needs_reconnect = true;
        assert!(choose(&[a], &req("github.com", None, None)).is_none());
    }

    #[test]
    fn wire_usernames_per_provider() {
        assert_eq!(wire_username(&c(Provider::Github, "github.com", "a", Method::Oauth)), "x-access-token");
        assert_eq!(wire_username(&c(Provider::Gitlab, "gitlab.com", "a", Method::Oauth)), "oauth2");
        assert_eq!(wire_username(&c(Provider::Gitlab, "gitlab.com", "a", Method::Token)), "a");
        assert_eq!(wire_username(&c(Provider::Bitbucket, "bitbucket.org", "a", Method::Token)), "x-bitbucket-api-token-auth");
        assert_eq!(wire_username(&c(Provider::Azure, "dev.azure.com", "me@corp", Method::Token)), "me@corp");
    }

    #[test]
    fn answers_with_stored_secret() {
        let list = vec![c(Provider::Github, "github.com", "alice", Method::Oauth)];
        let store = MemoryStore::default();
        store.set("github.com/alice", &Secret { access_token: "tok".into(), refresh_token: None, expires_at: None }).unwrap();
        let reply = answer_first(&list, &store, &NEVER, &req("github.com", None, None), 1000);
        assert_eq!(reply, Reply::Credentials { username: "x-access-token".into(), password: "tok".into() });
    }

    #[test]
    fn expired_secret_is_refreshed_and_saved() {
        let list = vec![c(Provider::Gitlab, "gitlab.com", "carol", Method::Oauth)];
        let store = MemoryStore::default();
        store.set("gitlab.com/carol", &Secret { access_token: "old".into(), refresh_token: Some("r1".into()), expires_at: Some(1000) }).unwrap();
        let fresh = Secret { access_token: "new".into(), refresh_token: Some("r2".into()), expires_at: Some(9000) };
        let reply = answer_first(&list, &store, &FakeRefresher(Ok(fresh.clone())), &req("gitlab.com", None, None), 990);
        assert_eq!(reply, Reply::Credentials { username: "oauth2".into(), password: "new".into() });
        assert_eq!(store.get("gitlab.com/carol"), Some(fresh), "rotated refresh token stored");
    }

    #[test]
    fn failed_refresh_asks_for_reconnect() {
        let list = vec![c(Provider::Gitlab, "gitlab.com", "carol", Method::Oauth)];
        let store = MemoryStore::default();
        store.set("gitlab.com/carol", &Secret { access_token: "old".into(), refresh_token: Some("r1".into()), expires_at: Some(1000) }).unwrap();
        let reply = answer_first(&list, &store, &FakeRefresher(Err("revoked".into())), &req("gitlab.com", None, None), 2000);
        assert_eq!(reply, Reply::Reconnect("gitlab.com/carol".into()));
    }

    #[test]
    fn missing_secret_or_no_match_answers_nothing() {
        let list = vec![c(Provider::Github, "github.com", "alice", Method::Oauth)];
        let store = MemoryStore::default();
        assert_eq!(answer_first(&list, &store, &NEVER, &req("github.com", None, None), 0), Reply::Nothing);
        assert_eq!(answer_first(&list, &store, &NEVER, &req("gitlab.com", None, None), 0), Reply::Nothing);
    }

    #[test]
    fn cli_connections_delegate() {
        let list = vec![c(Provider::Github, "github.com", "alice", Method::Cli)];
        let reply = answer_first(&list, &MemoryStore::default(), &NEVER, &req("github.com", None, None), 0);
        assert_eq!(reply, Reply::DelegateCli(Provider::Github));
    }

    #[test]
    fn formats_reply_for_git() {
        let r = Reply::Credentials { username: "u".into(), password: "p".into() };
        assert_eq!(format_reply(&r), "username=u\npassword=p\n");
        assert_eq!(format_reply(&Reply::Nothing), "");
    }
}
