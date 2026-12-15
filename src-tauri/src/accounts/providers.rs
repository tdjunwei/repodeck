//! Talking to GitHub, GitLab, Bitbucket and Azure DevOps.
//! Request building and response parsing are pure functions; HTTP is ureq.

use serde_json::Value;

use crate::accounts::helper::Refresher;
use crate::accounts::{Connection, Provider, Secret};
use crate::git::{GitError, GitResult};
use crate::manage::RemoteRepo;

pub const GITHUB_CLIENT_ID: &str = "Ov23li70MqTcK8uvZLX5";
pub const GITLAB_COM_CLIENT_ID: &str = "c72c9bd25542b6f11ce59044027690a699125c0436028f9362b23b927ac3a765";
const GITHUB_SCOPES: &str = "repo read:user read:org write:public_key";
const GITLAB_SCOPES: &str = "api read_user read_repository write_repository";

// ---------------------------------------------------------------- pure parts

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceStart {
    pub device_code: String,
    pub user_code: String,
    pub verification_uri: String,
    pub interval: u64,
    pub expires_in: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DevicePoll {
    Pending,
    SlowDown,
    Done(Secret),
    Denied(String),
}

fn s(v: &Value, k: &str) -> Option<String> {
    v.get(k).and_then(Value::as_str).filter(|x| !x.is_empty()).map(str::to_string)
}

pub fn parse_device_start(v: &Value) -> Option<DeviceStart> {
    Some(DeviceStart {
        device_code: s(v, "device_code")?,
        user_code: s(v, "user_code")?,
        verification_uri: s(v, "verification_uri_complete").or_else(|| s(v, "verification_uri"))?,
        interval: v.get("interval").and_then(Value::as_u64).unwrap_or(5),
        expires_in: v.get("expires_in").and_then(Value::as_u64).unwrap_or(900),
    })
}

pub fn parse_token(v: &Value, now: i64) -> Option<Secret> {
    Some(Secret {
        access_token: s(v, "access_token")?,
        refresh_token: s(v, "refresh_token"),
        expires_at: v.get("expires_in").and_then(Value::as_i64).map(|e| now + e),
    })
}

pub fn parse_poll(v: &Value, now: i64) -> DevicePoll {
    match v.get("error").and_then(Value::as_str) {
        Some("authorization_pending") => DevicePoll::Pending,
        Some("slow_down") => DevicePoll::SlowDown,
        Some("access_denied") => DevicePoll::Denied("Sign-in was cancelled.".into()),
        Some("expired_token") => DevicePoll::Denied("The code expired. Start again.".into()),
        Some(other) => DevicePoll::Denied(s(v, "error_description").unwrap_or_else(|| other.to_string())),
        None => match parse_token(v, now) {
            Some(t) => DevicePoll::Done(t),
            None => DevicePoll::Denied("Unexpected answer from the server.".into()),
        },
    }
}

pub fn parse_whoami(p: Provider, v: &Value) -> Option<String> {
    match p {
        Provider::Github => s(v, "login"),
        Provider::Gitlab => s(v, "username"),
        Provider::Bitbucket => s(v, "username").or_else(|| s(v, "nickname")),
        Provider::Azure => s(v, "emailAddress").or_else(|| s(v, "publicAlias")),
        // Cloud gives the email (when visible) and accountId; Data Center the user name
        Provider::Jira => s(v, "emailAddress").filter(|e| !e.is_empty()).or_else(|| s(v, "name")).or_else(|| s(v, "accountId")),
    }
}

/// "https://user@host/path" -> "https://host/path"
fn strip_userinfo(url: &str) -> String {
    match url.split_once("://") {
        Some((scheme, rest)) => {
            let rest = match rest.split_once('/') {
                Some((auth, path)) => {
                    let host = auth.rsplit('@').next().unwrap_or(auth);
                    format!("{host}/{path}")
                }
                None => rest.rsplit('@').next().unwrap_or(rest).to_string(),
            };
            format!("{scheme}://{rest}")
        }
        None => url.to_string(),
    }
}

fn repo(full_name: String, owner: String, name: String, clone: String, ssh: String, private: bool, desc: Option<String>, pushed: Option<String>) -> RemoteRepo {
    RemoteRepo { full_name, owner, name, clone_url: clone, ssh_url: ssh, private, description: desc, pushed_at: pushed }
}

/// email (lower-cased) -> GitHub picture, from a `GET /repos/{o}/{r}/commits`
/// page. Only GitHub's own avatar host is accepted.
pub fn parse_commit_avatars(v: &Value) -> std::collections::HashMap<String, String> {
    let mut out = std::collections::HashMap::new();
    for c in v.as_array().into_iter().flatten() {
        let email = c.pointer("/commit/author/email").and_then(Value::as_str).map(|e| e.trim().to_lowercase());
        let url = c.pointer("/author/avatar_url").and_then(Value::as_str);
        if let (Some(e), Some(u)) = (email, url) {
            if !e.is_empty() && u.starts_with("https://avatars.githubusercontent.com/") {
                out.entry(e).or_insert_with(|| u.to_string());
            }
        }
    }
    out
}

/// REST API root for a GitHub host (github.com or GitHub Enterprise Server).
pub fn github_api(host: &str) -> String {
    if host.eq_ignore_ascii_case("github.com") {
        "https://api.github.com".into()
    } else {
        format!("https://{}/api/v3", host.to_lowercase())
    }
}

/// (host, "owner/name") of a remote on any host, HTTPS or SSH.
pub fn repo_target(url: &str) -> Option<(String, String)> {
    let (host, path) = crate::git::remote_host_path(url).or_else(|| crate::ssh::ssh_host_path(url))?;
    let slug = path.trim_matches('/').trim_end_matches(".git").to_string();
    (slug.contains('/') && !host.is_empty() && crate::pulls::plain_path(&slug)).then_some((host, slug))
}

/// "owner/name" of a github.com remote (HTTPS or SSH).
pub fn github_slug(url: &str) -> Option<String> {
    let u = url.trim();
    let rest = if let Some(r) = u.strip_prefix("git@github.com:") {
        r
    } else {
        let r = u.strip_prefix("https://").or_else(|| u.strip_prefix("http://"))?;
        let (host, path) = r.split_once('/')?;
        if !host.rsplit('@').next()?.eq_ignore_ascii_case("github.com") {
            return None;
        }
        path
    };
    let slug = rest.trim_end_matches('/').trim_end_matches(".git");
    (slug.split('/').count() == 2 && !slug.starts_with('/')).then(|| slug.to_string())
}

fn url_encode(s: &str) -> String {
    s.bytes()
        .map(|x| if x.is_ascii_alphanumeric() || b"-._~/".contains(&x) { (x as char).to_string() } else { format!("%{x:02X}") })
        .collect()
}

/// Pictures of the authors of a GitHub repo's recent commits: `branch` (the
/// checked-out one) first, then the default branch.
pub fn commit_avatars(
    c: &Connection,
    secret: &Secret,
    slug: &str,
    branch: Option<&str>,
) -> GitResult<std::collections::HashMap<String, String>> {
    let auth = auth_header(c, secret);
    let mut out = std::collections::HashMap::new();
    let mut queries: Vec<String> = vec![];
    if let Some(b) = branch.filter(|b| !b.is_empty() && *b != "HEAD") {
        queries.push(format!("sha={}&", url_encode(b)));
    }
    queries.push(String::new());
    let last = queries.len() - 1;
    for (qi, q) in queries.iter().enumerate() {
        for page in 1..=2 {
            let url = format!("{}/repos/{slug}/commits?{q}per_page=100&page={page}", github_api(&c.host));
            let (st, v) = get_json(&url, &auth)?;
            // a branch that was never pushed: go on with the default branch
            if qi < last && (st == 404 || st == 422) {
                break;
            }
            let v = ok(st, v, "Reading commit authors")?;
            let n = v.as_array().map_or(0, Vec::len);
            for (k, val) in parse_commit_avatars(&v) {
                out.entry(k).or_insert(val);
            }
            if n < 100 {
                break;
            }
        }
    }
    Ok(out)
}

pub fn parse_github_repos(v: &Value) -> Vec<RemoteRepo> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| {
            Some(repo(
                s(r, "full_name")?,
                r.get("owner").and_then(|o| s(o, "login")).unwrap_or_default(),
                s(r, "name")?,
                s(r, "clone_url")?,
                s(r, "ssh_url").unwrap_or_default(),
                r.get("private").and_then(Value::as_bool).unwrap_or(false),
                s(r, "description"),
                s(r, "pushed_at"),
            ))
        })
        .collect()
}

pub fn parse_gitlab_projects(v: &Value) -> Vec<RemoteRepo> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| {
            Some(repo(
                s(r, "path_with_namespace")?,
                r.get("namespace").and_then(|n| s(n, "full_path")).unwrap_or_default(),
                s(r, "path")?,
                s(r, "http_url_to_repo")?,
                s(r, "ssh_url_to_repo").unwrap_or_default(),
                s(r, "visibility").as_deref() != Some("public"),
                s(r, "description"),
                s(r, "last_activity_at"),
            ))
        })
        .collect()
}

/// One page of Bitbucket repositories plus the next page URL.
pub fn parse_bitbucket_page(v: &Value) -> (Vec<RemoteRepo>, Option<String>) {
    let repos = v
        .get("values")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|r| {
            let clone = r.pointer("/links/clone")?.as_array()?;
            let link = |kind: &str| clone.iter().find(|c| s(c, "name").as_deref() == Some(kind)).and_then(|c| s(c, "href"));
            Some(repo(
                s(r, "full_name")?,
                r.get("workspace").and_then(|w| s(w, "slug")).unwrap_or_default(),
                s(r, "name")?,
                strip_userinfo(&link("https")?),
                link("ssh").unwrap_or_default(),
                r.get("is_private").and_then(Value::as_bool).unwrap_or(true),
                s(r, "description"),
                s(r, "updated_on"),
            ))
        })
        .collect();
    (repos, s(v, "next"))
}

/// Bitbucket Data Center: a page of /rest/api/1.0/repos and the next start, if any.
pub fn parse_bitbucket_server_page(v: &Value) -> (Vec<RemoteRepo>, Option<u64>) {
    let repos = v
        .get("values")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|r| {
            let clone = r.pointer("/links/clone")?.as_array()?;
            let link = |kind: &str| clone.iter().find(|c| s(c, "name").as_deref() == Some(kind)).and_then(|c| s(c, "href"));
            let key = r.pointer("/project/key").and_then(Value::as_str)?.to_string();
            let slug = s(r, "slug")?;
            Some(repo(
                format!("{key}/{slug}"),
                key,
                s(r, "name").unwrap_or(slug),
                strip_userinfo(&link("http")?),
                link("ssh").unwrap_or_default(),
                !r.get("public").and_then(Value::as_bool).unwrap_or(false),
                s(r, "description"),
                None,
            ))
        })
        .collect();
    let last = v.get("isLastPage").and_then(Value::as_bool).unwrap_or(true);
    (repos, if last { None } else { v.get("nextPageStart").and_then(Value::as_u64) })
}

/// What the user typed for a Bitbucket server -> (host name, root URL).
/// "git.corp" -> ("git.corp", "https://git.corp"); "http://git.corp:7990/bb/" -> ("git.corp", "http://git.corp:7990/bb").
pub fn parse_server(input: &str) -> Option<(String, String)> {
    let t = input.trim().trim_end_matches('/');
    let (scheme, rest) = match t.split_once("://") {
        Some((s, r)) if s.eq_ignore_ascii_case("http") || s.eq_ignore_ascii_case("https") => (s.to_lowercase(), r),
        Some(_) => return None,
        None => ("https".to_string(), t),
    };
    let (auth, path) = rest.split_once('/').map_or((rest, ""), |(a, p)| (a, p));
    let name = auth.split(':').next()?.to_lowercase();
    if name.is_empty() || name.contains('@') || name.contains(' ') {
        return None;
    }
    let path = path.trim_matches('/');
    let root = if path.is_empty() { format!("{scheme}://{}", auth.to_lowercase()) } else { format!("{scheme}://{}/{path}", auth.to_lowercase()) };
    Some((name, root))
}

/// A Bitbucket Data Center connection's root URL.
pub fn server_root(c: &Connection) -> String {
    c.base_url.clone().unwrap_or_else(|| format!("https://{}", c.host))
}

/// Jira Cloud sites live on atlassian.net (older ones on jira.com).
pub fn is_jira_cloud(c: &Connection) -> bool {
    let h = c.host.to_lowercase();
    c.provider == Provider::Jira && (h.ends_with(".atlassian.net") || h.ends_with(".jira.com"))
}

/// Bitbucket Data Center / Server: any Bitbucket host but bitbucket.org.
pub fn is_bitbucket_server(c: &Connection) -> bool {
    c.provider == Provider::Bitbucket && !c.host.eq_ignore_ascii_case("bitbucket.org")
}

pub fn parse_azure_repos(org: &str, v: &Value) -> Vec<RemoteRepo> {
    v.get("value")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|r| {
            let project = r.get("project").and_then(|p| s(p, "name")).unwrap_or_default();
            let name = s(r, "name")?;
            Some(repo(
                format!("{org}/{project}/{name}"),
                format!("{org}/{project}"),
                name,
                strip_userinfo(&s(r, "remoteUrl")?),
                s(r, "sshUrl").unwrap_or_default(),
                true,
                None,
                None,
            ))
        })
        .collect()
}

pub fn basic(user: &str, pass: &str) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let input = format!("{user}:{pass}").into_bytes();
    let mut out = String::new();
    for chunk in input.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = (b[0] as u32) << 16 | (b[1] as u32) << 8 | b[2] as u32;
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(T[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    format!("Basic {out}")
}

// ---------------------------------------------------------------- HTTP

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(std::time::Duration::from_secs(30)))
        .user_agent("RepoDeck")
        // Bitbucket answers diffs with a redirect on the same host
        .redirect_auth_headers(ureq::config::RedirectAuthHeaders::SameHost)
        .build()
        .into()
}

fn read(mut resp: ureq::http::Response<ureq::Body>) -> GitResult<(u16, Value)> {
    let status = resp.status().as_u16();
    let text = resp.body_mut().read_to_string().map_err(|e| GitError::Failed(e.to_string()))?;
    let v = serde_json::from_str(&text).unwrap_or(Value::Null);
    Ok((status, v))
}

fn post_form(url: &str, form: &[(&str, &str)]) -> GitResult<(u16, Value)> {
    let resp = agent()
        .post(url)
        .header("Accept", "application/json")
        .send_form(form.iter().copied())
        .map_err(|e| GitError::Failed(format!("{url}: {e}")))?;
    read(resp)
}

/// POST / PUT / PATCH a JSON body.
pub(crate) fn send_json(method: &str, url: &str, auth: &str, body: &Value) -> GitResult<(u16, Value)> {
    let a = agent();
    let req = match method {
        "PUT" => a.put(url),
        "PATCH" => a.patch(url),
        _ => a.post(url),
    };
    let resp = req
        .header("Accept", if url.contains("api.github.com") || url.contains("/api/v3/") { "application/vnd.github+json" } else { "application/json" })
        .header("Authorization", auth)
        .send_json(body)
        .map_err(|e| GitError::Failed(format!("{url}: {e}")))?;
    read(resp)
}

/// POST JSON with arbitrary headers (AI APIs).
pub(crate) fn post_json(url: &str, headers: &[(&str, &str)], body: &Value) -> GitResult<(u16, Value)> {
    let mut req = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(std::time::Duration::from_secs(180)))
        .user_agent("RepoDeck")
        .build()
        .new_agent()
        .post(url);
    for (k, v) in headers {
        req = req.header(*k, *v);
    }
    let resp = req.send_json(body).map_err(|e| GitError::Failed(format!("{url}: {e}")))?;
    read(resp)
}

/// GET as text with an Accept header (e.g. a PR as a diff).
pub(crate) fn get_text(url: &str, auth: &str, accept: &str) -> GitResult<(u16, String)> {
    let mut resp = agent()
        .get(url)
        .header("Accept", accept)
        .header("Authorization", auth)
        .call()
        .map_err(|e| GitError::Failed(format!("{url}: {e}")))?;
    let status = resp.status().as_u16();
    let text = resp.body_mut().with_config().limit(20 * 1024 * 1024).read_to_string().map_err(|e| GitError::Failed(e.to_string()))?;
    Ok((status, text))
}

/// GET JSON and one response header.
pub(crate) fn get_json_with_header(url: &str, auth: &str, header: &str) -> GitResult<(u16, Value, Option<String>)> {
    let resp = agent()
        .get(url)
        .header("Accept", "application/json")
        .header("Authorization", auth)
        .call()
        .map_err(|e| GitError::Failed(format!("{url}: {e}")))?;
    let h = resp.headers().get(header).and_then(|v| v.to_str().ok()).map(str::to_string);
    let (s, v) = read(resp)?;
    Ok((s, v, h))
}

pub(crate) fn get_json(url: &str, auth: &str) -> GitResult<(u16, Value)> {
    let resp = agent()
        .get(url)
        .header("Accept", "application/json")
        .header("Authorization", auth)
        .call()
        .map_err(|e| GitError::Failed(format!("{url}: {e}")))?;
    read(resp)
}

pub(crate) fn ok(status: u16, v: Value, what: &str) -> GitResult<Value> {
    if (200..300).contains(&status) {
        return Ok(v);
    }
    if s(&v, "error").as_deref() == Some("invalid_client") {
        return Err(GitError::Failed(format!(
            "{what}: the service refused RepoDeck's client ID. On GitLab the application must not be Confidential and must allow the device authorization grant."
        )));
    }
    if s(&v, "error").as_deref() == Some("insufficient_scope") {
        return Err(GitError::Failed(format!(
            "{what}: this sign-in doesn't allow it. Disconnect and connect the account again (GitLab needs the api scope)."
        )));
    }
    if let Some(desc) = s(&v, "error_description").or_else(|| s(&v, "message")) {
        return Err(GitError::Failed(format!("{what}: {desc}")));
    }
    if status == 401 || status == 403 {
        Err(GitError::Failed(format!("{what}: the token was rejected ({status}). Check it and its permissions.")))
    } else {
        Err(GitError::Failed(format!("{what}: server answered {status}")))
    }
}

fn now() -> i64 {
    crate::accounts::helper::now()
}

/// Header for REST calls with a connection's secret.
pub fn auth_header(c: &Connection, secret: &Secret) -> String {
    match c.provider {
        // Data Center HTTP access tokens are bearer tokens
        Provider::Bitbucket if is_bitbucket_server(c) => format!("Bearer {}", secret.access_token),
        Provider::Bitbucket => basic(c.login.as_deref().unwrap_or(&c.username), &secret.access_token),
        Provider::Azure => basic("", &secret.access_token),
        Provider::Jira if is_jira_cloud(c) => basic(c.login.as_deref().unwrap_or(&c.username), &secret.access_token),
        // Data Center personal access tokens
        Provider::Jira => format!("Bearer {}", secret.access_token),
        _ => format!("Bearer {}", secret.access_token),
    }
}

pub fn client_id_for(p: Provider, host: &str, custom: Option<&str>) -> Option<String> {
    if let Some(c) = custom.filter(|c| !c.trim().is_empty()) {
        return Some(c.trim().to_string());
    }
    match (p, host) {
        (Provider::Github, "github.com") => Some(GITHUB_CLIENT_ID.into()),
        (Provider::Gitlab, "gitlab.com") => Some(GITLAB_COM_CLIENT_ID.into()),
        _ => None,
    }
}

pub fn device_start(p: Provider, host: &str, client_id: &str) -> GitResult<DeviceStart> {
    let (status, v) = match p {
        Provider::Github => post_form(&format!("https://{host}/login/device/code"), &[("client_id", client_id), ("scope", GITHUB_SCOPES)])?,
        Provider::Gitlab => post_form(
            &format!("https://{host}/oauth/authorize_device"),
            &[("client_id", client_id), ("scope", GITLAB_SCOPES)],
        )?,
        _ => return Err(GitError::Failed("Browser sign-in is not available for this service.".into())),
    };
    let v = ok(status, v, "Starting sign-in")?;
    parse_device_start(&v).ok_or_else(|| GitError::Failed("Unexpected answer when starting sign-in.".into()))
}

pub fn device_poll(p: Provider, host: &str, client_id: &str, device_code: &str) -> GitResult<DevicePoll> {
    let grant = "urn:ietf:params:oauth:grant-type:device_code";
    let url = match p {
        Provider::Github => format!("https://{host}/login/oauth/access_token"),
        Provider::Gitlab => format!("https://{host}/oauth/token"),
        _ => return Err(GitError::Failed("Browser sign-in is not available for this service.".into())),
    };
    let (_, v) = post_form(&url, &[("client_id", client_id), ("device_code", device_code), ("grant_type", grant)])?;
    Ok(parse_poll(&v, now()))
}

/// The account name a token belongs to.
pub fn whoami(p: Provider, host: &str, auth: &str) -> GitResult<String> {
    if p == Provider::Bitbucket && !host.eq_ignore_ascii_case("bitbucket.org") {
        // Data Center has no "me" endpoint; every REST answer names the user in X-AUSERNAME.
        // `host` is the server's root URL here.
        let (status, v, user) = get_json_with_header(&format!("{host}/rest/api/1.0/repos?limit=1"), auth, "X-AUSERNAME")?;
        ok(status, v, "Checking the account")?;
        return user.filter(|u| !u.trim().is_empty()).map(|u| u.trim().to_string()).ok_or_else(|| {
            GitError::Failed("This token belongs to a project or repository, not a person. Use a personal HTTP access token.".into())
        });
    }
    let url = match p {
        Provider::Github => format!("{}/user", github_api(host)),
        Provider::Gitlab => format!("https://{host}/api/v4/user"),
        Provider::Bitbucket => "https://api.bitbucket.org/2.0/user".to_string(),
        Provider::Azure => "https://app.vssps.visualstudio.com/_apis/profile/profiles/me?api-version=7.1".to_string(),
        // `host` is the site's root URL here
        Provider::Jira => format!("{host}/rest/api/2/myself"),
    };
    let (status, v) = get_json(&url, auth)?;
    let v = ok(status, v, "Checking the account")?;
    parse_whoami(p, &v).ok_or_else(|| GitError::Failed("Couldn't read the account name.".into()))
}

pub fn list_repos(c: &Connection, secret: &Secret) -> GitResult<Vec<RemoteRepo>> {
    let auth = auth_header(c, secret);
    let mut out = vec![];
    match c.provider {
        Provider::Github => {
            for page in 1..=20 {
                let url = format!("{}/user/repos?per_page=100&sort=pushed&affiliation=owner,collaborator,organization_member&page={page}", github_api(&c.host));
                let (st, v) = get_json(&url, &auth)?;
                let batch = parse_github_repos(&ok(st, v, "Listing repositories")?);
                let n = batch.len();
                out.extend(batch);
                if n < 100 {
                    break;
                }
            }
        }
        Provider::Gitlab => {
            for page in 1..=20 {
                let url = format!(
                    "https://{}/api/v4/projects?membership=true&per_page=100&order_by=last_activity_at&page={page}",
                    c.host
                );
                let (st, v) = get_json(&url, &auth)?;
                let batch = parse_gitlab_projects(&ok(st, v, "Listing projects")?);
                let n = batch.len();
                out.extend(batch);
                if n < 100 {
                    break;
                }
            }
        }
        Provider::Bitbucket if is_bitbucket_server(c) => {
            let mut start = Some(0u64);
            let mut pages = 0;
            while let Some(st) = start.take() {
                let url = format!("{}/rest/api/1.0/repos?limit=100&start={st}", server_root(c));
                let (code, v) = get_json(&url, &auth)?;
                let (batch, next) = parse_bitbucket_server_page(&ok(code, v, "Listing repositories")?);
                out.extend(batch);
                pages += 1;
                if pages < 20 {
                    start = next;
                }
            }
        }
        Provider::Bitbucket => {
            let mut url = Some("https://api.bitbucket.org/2.0/repositories?role=member&pagelen=100".to_string());
            let mut pages = 0;
            while let Some(u) = url.take() {
                let (st, v) = get_json(&u, &auth)?;
                let (batch, next) = parse_bitbucket_page(&ok(st, v, "Listing repositories")?);
                out.extend(batch);
                pages += 1;
                if pages < 20 {
                    url = next;
                }
            }
        }
        Provider::Jira => {}
        Provider::Azure => {
            for org in &c.orgs {
                let url = format!("https://dev.azure.com/{org}/_apis/git/repositories?api-version=7.1");
                let (st, v) = get_json(&url, &auth)?;
                out.extend(parse_azure_repos(org, &ok(st, v, &format!("Listing repositories in {org}"))?));
            }
        }
    }
    Ok(out)
}

/// Refreshes GitLab OAuth tokens (public client: no secret needed).
pub struct OauthRefresher;

impl Refresher for OauthRefresher {
    fn refresh(&self, c: &Connection, secret: &Secret) -> GitResult<Secret> {
        let rt = secret.refresh_token.as_deref().ok_or_else(|| GitError::Failed("no refresh token".into()))?;
        if c.provider != Provider::Gitlab {
            return Err(GitError::Failed("this token can't be refreshed".into()));
        }
        let client_id = client_id_for(c.provider, &c.host, c.client_id.as_deref())
            .ok_or_else(|| GitError::Failed("no client id".into()))?;
        let (status, v) = post_form(
            &format!("https://{}/oauth/token", c.host),
            &[("grant_type", "refresh_token"), ("refresh_token", rt), ("client_id", &client_id)],
        )?;
        let v = ok(status, v, "Refreshing the sign-in")?;
        parse_token(&v, now()).ok_or_else(|| GitError::Failed("Unexpected answer when refreshing.".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn github_api_base_follows_the_host() {
        assert_eq!(github_api("github.com"), "https://api.github.com");
        assert_eq!(github_api("GitHub.com"), "https://api.github.com");
        assert_eq!(github_api("ghe.corp.com"), "https://ghe.corp.com/api/v3");
    }

    #[test]
    fn repo_target_reads_host_and_owner_name_from_any_remote() {
        assert_eq!(repo_target("https://ghe.corp.com/team/app.git"), Some(("ghe.corp.com".into(), "team/app".into())));
        assert_eq!(repo_target("git@ghe.corp.com:team/app.git"), Some(("ghe.corp.com".into(), "team/app".into())));
        assert_eq!(repo_target("https://x@github.com/o/r"), Some(("github.com".into(), "o/r".into())));
        assert_eq!(repo_target("https://gitlab.com/group/sub/r.git"), Some(("gitlab.com".into(), "group/sub/r".into())));
        assert_eq!(repo_target("/local"), None);
    }

    #[test]
    fn commit_list_maps_author_emails_to_pictures() {
        let v: Value = serde_json::from_str(r#"[
            {"commit":{"author":{"email":"Me@X.com"}},"author":{"avatar_url":"https://avatars.githubusercontent.com/u/1?v=4"}},
            {"commit":{"author":{"email":"me@x.com"}},"author":{"avatar_url":"https://avatars.githubusercontent.com/u/9?v=4"}},
            {"commit":{"author":{"email":"ghost@x.com"}},"author":null},
            {"commit":{"author":{"email":"bad@x.com"}},"author":{"avatar_url":"http://evil.example/p.png"}}
        ]"#).unwrap();
        let m = parse_commit_avatars(&v);
        assert_eq!(m.len(), 1, "{m:?}");
        assert_eq!(m.get("me@x.com").map(String::as_str), Some("https://avatars.githubusercontent.com/u/1?v=4"), "first wins, lower-cased");
    }

    #[test]
    fn owner_and_name_from_github_remotes() {
        assert_eq!(github_slug("https://github.com/a/b.git").as_deref(), Some("a/b"));
        assert_eq!(github_slug("git@github.com:a/b.git").as_deref(), Some("a/b"));
        assert_eq!(github_slug("https://x@github.com/a/b").as_deref(), Some("a/b"));
        assert_eq!(github_slug("https://gitlab.com/a/b.git"), None);
    }
    use serde_json::json;

    #[test]
    fn device_start_parses_github_and_gitlab_shapes() {
        let gh = json!({"device_code":"d1","user_code":"ABCD-1234","verification_uri":"https://github.com/login/device","expires_in":899,"interval":5});
        let s = parse_device_start(&gh).unwrap();
        assert_eq!((s.device_code.as_str(), s.user_code.as_str(), s.interval), ("d1", "ABCD-1234", 5));
        assert_eq!(s.verification_uri, "https://github.com/login/device");

        let gl = json!({"device_code":"d2","user_code":"XYZ","verification_uri":"https://gitlab.com/oauth/device","verification_uri_complete":"https://gitlab.com/oauth/device?user_code=XYZ","expires_in":300,"interval":5});
        let s = parse_device_start(&gl).unwrap();
        assert_eq!(s.verification_uri, "https://gitlab.com/oauth/device?user_code=XYZ", "prefer the complete link");
    }

    #[test]
    fn device_poll_maps_errors_and_success() {
        assert_eq!(parse_poll(&json!({"error":"authorization_pending"}), 100), DevicePoll::Pending);
        assert_eq!(parse_poll(&json!({"error":"slow_down"}), 100), DevicePoll::SlowDown);
        assert!(matches!(parse_poll(&json!({"error":"access_denied"}), 100), DevicePoll::Denied(_)));
        assert!(matches!(parse_poll(&json!({"error":"expired_token"}), 100), DevicePoll::Denied(_)));
        assert_eq!(
            parse_poll(&json!({"access_token":"t","token_type":"bearer"}), 100),
            DevicePoll::Done(Secret { access_token: "t".into(), refresh_token: None, expires_at: None })
        );
        assert_eq!(
            parse_poll(&json!({"access_token":"t","refresh_token":"r","expires_in":7200}), 100),
            DevicePoll::Done(Secret { access_token: "t".into(), refresh_token: Some("r".into()), expires_at: Some(7300) })
        );
    }

    #[test]
    fn whoami_parsers() {
        assert_eq!(parse_whoami(Provider::Github, &json!({"login":"octo"})), Some("octo".into()));
        assert_eq!(parse_whoami(Provider::Gitlab, &json!({"username":"gl"})), Some("gl".into()));
        assert_eq!(parse_whoami(Provider::Bitbucket, &json!({"username":"bb","display_name":"B"})), Some("bb".into()));
        assert_eq!(
            parse_whoami(Provider::Azure, &json!({"displayName":"Me","emailAddress":"me@corp.com"})),
            Some("me@corp.com".into())
        );
        assert_eq!(parse_whoami(Provider::Github, &json!({})), None);
    }

    #[test]
    fn parses_github_repos() {
        let v = json!([{"full_name":"org/app","owner":{"login":"org"},"name":"app","clone_url":"https://github.com/org/app.git","ssh_url":"git@github.com:org/app.git","private":true,"description":null,"pushed_at":"2026-12-01T00:00:00Z"}]);
        let r = parse_github_repos(&v);
        assert_eq!(r.len(), 1);
        assert_eq!((r[0].full_name.as_str(), r[0].owner.as_str(), r[0].private), ("org/app", "org", true));
    }

    #[test]
    fn parses_gitlab_projects() {
        let v = json!([{"path_with_namespace":"group/sub/app","path":"app","namespace":{"full_path":"group/sub"},"http_url_to_repo":"https://gitlab.com/group/sub/app.git","ssh_url_to_repo":"git@gitlab.com:group/sub/app.git","visibility":"private","description":"d","last_activity_at":"2026-12-02T00:00:00Z"}]);
        let r = parse_gitlab_projects(&v);
        assert_eq!((r[0].full_name.as_str(), r[0].owner.as_str(), r[0].name.as_str()), ("group/sub/app", "group/sub", "app"));
        assert!(r[0].private);
        assert_eq!(r[0].clone_url, "https://gitlab.com/group/sub/app.git");
    }

    #[test]
    fn parses_bitbucket_repos_and_strips_user_from_clone_url() {
        let v = json!({"values":[{"full_name":"ws/app","name":"app","is_private":true,"description":"","updated_on":"2026-12-03T00:00:00Z","workspace":{"slug":"ws"},"links":{"clone":[{"name":"https","href":"https://someone@bitbucket.org/ws/app.git"},{"name":"ssh","href":"git@bitbucket.org:ws/app.git"}]}}],"next":"https://api.bitbucket.org/2.0/repositories?page=2"});
        let (r, next) = parse_bitbucket_page(&v);
        assert_eq!(r[0].clone_url, "https://bitbucket.org/ws/app.git");
        assert_eq!(r[0].owner, "ws");
        assert_eq!(r[0].description, None, "empty description becomes None");
        assert_eq!(next.as_deref(), Some("https://api.bitbucket.org/2.0/repositories?page=2"));
    }

    #[test]
    fn parses_azure_repos() {
        let v = json!({"value":[{"name":"app","remoteUrl":"https://contoso@dev.azure.com/contoso/proj/_git/app","sshUrl":"git@ssh.dev.azure.com:v3/contoso/proj/app","project":{"name":"proj"}}]});
        let r = parse_azure_repos("contoso", &v);
        assert_eq!(r[0].full_name, "contoso/proj/app");
        assert_eq!(r[0].owner, "contoso/proj");
        assert_eq!(r[0].clone_url, "https://dev.azure.com/contoso/proj/_git/app");
        assert!(r[0].private);
    }

    #[test]
    fn basic_auth_header() {
        assert_eq!(basic("me@x.com", "tok"), "Basic bWVAeC5jb206dG9r");
        assert_eq!(basic("", "pat"), "Basic OnBhdA==");
    }

    #[test]
    fn parses_bitbucket_server_repos() {
        let v = serde_json::json!({"isLastPage": false, "nextPageStart": 100, "values": [{
            "slug": "app", "name": "App", "public": false, "project": {"key": "PROJ"},
            "links": {"clone": [{"name": "http", "href": "https://me@git.corp/scm/proj/app.git"}, {"name": "ssh", "href": "ssh://git@git.corp:7999/proj/app.git"}]}
        }]});
        let (r, next) = parse_bitbucket_server_page(&v);
        assert_eq!(next, Some(100));
        assert_eq!((r[0].full_name.as_str(), r[0].clone_url.as_str()), ("PROJ/app", "https://git.corp/scm/proj/app.git"));
        assert!(r[0].private);
    }

    #[test]
    fn bitbucket_server_addresses() {
        assert_eq!(parse_server("git.corp"), Some(("git.corp".into(), "https://git.corp".into())));
        assert_eq!(parse_server("http://Git.Corp:7990/bitbucket/"), Some(("git.corp".into(), "http://git.corp:7990/bitbucket".into())));
        assert_eq!(parse_server("https://git.corp:8443"), Some(("git.corp".into(), "https://git.corp:8443".into())));
        assert_eq!(parse_server("ssh://git.corp"), None);
        assert_eq!(parse_server(""), None);
    }
}
