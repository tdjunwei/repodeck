//! AI help: commit messages, PR text and code review, through a local CLI
//! (Claude Code, Codex: the user's subscription) or an API key.

use serde::Serialize;

/// Never sent to an AI, whatever the user sets.
pub const ALWAYS_EXCLUDED: &[&str] = &[
    ".env*", "*.pem", "*.key", "*.p12", "*.pfx", "*.keystore", "*.jks", "*.secret", "id_rsa*", "id_ed25519*", "id_ecdsa*",
    "id_dsa*", "credentials.json", "credentials", ".git-credentials", ".npmrc", ".pypirc", ".netrc", ".htpasswd", "*.tfvars",
    "*.tfstate", "secrets.*", "*.kdbx",
];

/// gitignore-like patterns: `*` stays inside a folder, `**` crosses folders,
/// a trailing `/` means the whole folder, a pattern without `/` matches the
/// file name anywhere, one with `/` matches at any depth unless it starts with `/`.
pub fn glob(pattern: &str, path: &str) -> bool {
    fn m(p: &[u8], s: &[u8]) -> bool {
        if p.starts_with(b"**") {
            let rest = p[2..].strip_prefix(b"/").unwrap_or(&p[2..]);
            if rest.is_empty() {
                return true;
            }
            return (0..=s.len()).any(|k| (k == 0 || s[k - 1] == b'/') && m(rest, &s[k..])) || m(rest, s);
        }
        match (p.first(), s.first()) {
            (None, None) => true,
            (Some(b'*'), _) => m(&p[1..], s) || (!s.is_empty() && s[0] != b'/' && m(p, &s[1..])),
            (Some(b'?'), Some(c)) if *c != b'/' => m(&p[1..], &s[1..]),
            (Some(a), Some(b)) if a == b => m(&p[1..], &s[1..]),
            _ => false,
        }
    }
    let mut pat = pattern.trim().to_string();
    if pat.is_empty() {
        return false;
    }
    // a folder: everything under it; "secrets/*" also means the whole folder
    if pat.ends_with('/') {
        pat.push_str("**");
    } else if pat.ends_with("/*") {
        pat.push('*');
    }
    let path = path.trim_start_matches('/');
    if let Some(anchored) = pat.strip_prefix('/') {
        return m(anchored.as_bytes(), path.as_bytes());
    }
    if !pat.contains('/') {
        let name = path.rsplit('/').next().unwrap_or(path);
        return m(pat.as_bytes(), name.as_bytes());
    }
    // match from the root or from any folder boundary
    let b = path.as_bytes();
    (0..b.len()).any(|k| (k == 0 || b[k - 1] == b'/') && m(pat.as_bytes(), &b[k..]))
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Filtered {
    pub text: String,
    pub sent: Vec<String>,
    pub excluded: Vec<String>,
    /// Files left out because the size limit was reached.
    pub skipped: Vec<String>,
    pub truncated: bool,
}

/// Undo git's C-style quoting of a path ("a/my\tfile" -> a/my<TAB>file).
fn unquote(p: &str) -> String {
    let Some(inner) = p.strip_prefix('"').and_then(|x| x.strip_suffix('"')) else { return p.to_string() };
    let mut out: Vec<u8> = vec![];
    let b = inner.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'\\' && i + 1 < b.len() {
            let c = b[i + 1];
            if (b'0'..=b'7').contains(&c) && i + 3 < b.len() + 1 {
                let oct = std::str::from_utf8(&b[i + 1..(i + 4).min(b.len())]).unwrap_or("0");
                out.push(u8::from_str_radix(oct, 8).unwrap_or(b'?'));
                i += 4;
                continue;
            }
            out.push(match c {
                b'n' => b'\n',
                b't' => b'\t',
                other => other,
            });
            i += 2;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Every path a diff chunk touches (old and new names), from its ---/+++ and
/// rename lines. Empty when none can be read.
fn chunk_paths(chunk: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for l in chunk.lines().take(12) {
        let rest = l
            .strip_prefix("--- ")
            .or_else(|| l.strip_prefix("+++ "))
            .or_else(|| l.strip_prefix("rename from "))
            .or_else(|| l.strip_prefix("rename to "))
            .or_else(|| l.strip_prefix("copy from "))
            .or_else(|| l.strip_prefix("copy to "));
        let Some(raw) = rest else { continue };
        let p = unquote(raw.trim_end());
        if p == "/dev/null" {
            continue;
        }
        let p = if l.starts_with("---") || l.starts_with("+++") {
            p.strip_prefix("a/").or_else(|| p.strip_prefix("b/")).unwrap_or(&p).to_string()
        } else {
            p
        };
        if !out.contains(&p) {
            out.push(p);
        }
        if l.starts_with("@@") {
            break;
        }
    }
    if out.is_empty() {
        // mode-only or binary chunks have no ---/+++: read the plain header
        let first = chunk.lines().next().unwrap_or_default();
        if !first.contains('"') {
            if let Some((a, b)) = first.strip_prefix("diff --git a/").and_then(|r| r.split_once(" b/")) {
                out.push(a.to_string());
                if a != b {
                    out.push(b.to_string());
                }
            }
        }
    }
    out
}

/// Drop excluded files from a unified diff and cut it to `budget` characters,
/// sharing the budget between files so one huge file can't crowd out the rest.
/// A chunk whose paths can't be read is kept back.
pub fn filter_diff(diff: &str, extra: &[String], budget: usize) -> Filtered {
    let mut out = Filtered::default();
    let mut keep: Vec<(String, String)> = vec![];
    let chunks = diff.split("\ndiff --git ").enumerate().map(|(i, c)| if i == 0 { c.to_string() } else { format!("diff --git {c}") });
    for chunk in chunks {
        if !chunk.starts_with("diff --git ") {
            continue;
        }
        let paths = chunk_paths(&chunk);
        let Some(shown) = paths.last().cloned() else {
            out.excluded.push("(a file whose name couldn't be read)".into());
            continue;
        };
        let bad = paths
            .iter()
            .any(|p| ALWAYS_EXCLUDED.iter().any(|g| glob(g, p)) || extra.iter().any(|g| glob(g, p)));
        if bad {
            out.excluded.push(shown);
        } else {
            keep.push((shown, chunk));
        }
    }
    let per = if keep.is_empty() { budget } else { (budget / keep.len()).max(400) };
    for (p, chunk) in keep {
        if out.text.len() >= budget {
            out.skipped.push(p);
            out.truncated = true;
            continue;
        }
        out.sent.push(p);
        let chunk = chunk.trim_end();
        if chunk.len() > per {
            let mut cut = per;
            while !chunk.is_char_boundary(cut) {
                cut -= 1;
            }
            out.text.push_str(&chunk[..cut]);
            out.text.push_str(&format!("\n[diff cut: {} more characters]\n", chunk.len() - cut));
            out.truncated = true;
        } else {
            out.text.push_str(chunk);
            out.text.push('\n');
        }
    }
    out
}

/// Lines an AI likes to add that must never land in a commit or PR.
fn is_attribution(l: &str) -> bool {
    let t = l.trim().trim_start_matches(|c: char| !c.is_ascii()).trim().to_lowercase();
    t.starts_with("co-authored-by:")
        || t.starts_with("generated with [claude")
        || t.starts_with("generated with claude")
        || t.starts_with("generated with codex")
        || t.starts_with("claude-session:")
        || t.contains("claude.ai/code")
}

/// Remove a code fence only when it wraps the whole answer.
fn strip_fences(s: &str) -> String {
    let t = s.trim();
    let lines: Vec<&str> = t.lines().collect();
    if lines.len() >= 2 && lines[0].trim_start().starts_with("```") && lines[lines.len() - 1].trim() == "```" {
        lines[1..lines.len() - 1].join("\n")
    } else {
        t.to_string()
    }
}

fn no_emoji(s: &str) -> String {
    s.chars()
        .filter(|c| {
            let u = *c as u32;
            !((0x1F300..=0x1FAFF).contains(&u) || (0x2600..=0x27BF).contains(&u) || u == 0xFE0F)
        })
        .collect()
}

fn clean(s: &str) -> String {
    let text = no_emoji(&strip_fences(s));
    let lines: Vec<&str> = text.lines().filter(|l| !is_attribution(l)).collect();
    lines.join("\n").trim().to_string()
}

/// (summary, body) from a model's answer.
pub fn parse_message(out: &str) -> (String, String) {
    let text = clean(out);
    let mut lines = text.lines();
    let summary = lines.next().unwrap_or_default().trim().to_string();
    let body = lines.collect::<Vec<_>>().join("\n").trim().to_string();
    (summary, body)
}

/// (title, body) from "Title: …" then the body; drops any Test Plan section.
pub fn parse_pr(out: &str) -> (String, String) {
    let text = clean(out);
    let mut lines = text.lines();
    let first = lines.next().unwrap_or_default();
    let title = first.trim().trim_start_matches("Title:").trim().trim_start_matches('#').trim().to_string();
    let mut body = vec![];
    let mut skipping = false;
    for l in lines {
        let h = l.trim_start();
        if h.starts_with('#') {
            skipping = h.to_lowercase().contains("test plan");
        }
        if !skipping {
            body.push(l);
        }
    }
    (title, body.join("\n").trim().to_string())
}

#[derive(Debug, Clone, Serialize, serde::Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Finding {
    #[serde(default)]
    pub severity: String,
    #[serde(default)]
    pub file: String,
    #[serde(default)]
    pub line: Option<u64>,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub detail: String,
}

/// The JSON array of findings inside a model's answer.
pub fn parse_review(out: &str) -> Result<Vec<Finding>, String> {
    let start = out.find('[').ok_or("The AI answer had no findings list.")?;
    let end = out.rfind(']').ok_or("The AI answer had no findings list.")?;
    serde_json::from_str(&out[start..=end]).map_err(|e| format!("Couldn't read the AI's findings: {e}"))
}

// ---------------------------------------------------------------- running a model

use crate::accounts::{Keychain, Secret, SecretStore};
use crate::config::Settings;
use crate::git::{self, GitError, GitResult};
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

const ANTHROPIC_DEFAULT_MODEL: &str = "claude-sonnet-5-5";

/// Where a CLI lives: the usual user and Homebrew folders first (a GUI app's
/// PATH often lacks them), then PATH.
pub fn find_cli(name: &str) -> Option<PathBuf> {
    let home = crate::platform::home_dir();
    let mut dirs: Vec<PathBuf> = vec![
        home.join(".local/bin"),
        home.join(".claude/local"),
        home.join(".npm-global/bin"),
        home.join(".bun/bin"),
        PathBuf::from("/opt/homebrew/bin"),
        PathBuf::from("/usr/local/bin"),
    ];
    if cfg!(windows) {
        if let Some(a) = std::env::var_os("APPDATA") {
            dirs.push(PathBuf::from(a).join("npm"));
        }
    }
    dirs.extend(std::env::split_paths(&crate::platform::search_path()));
    let names: Vec<String> = if cfg!(windows) {
        vec![format!("{name}.exe"), format!("{name}.cmd"), name.to_string()]
    } else {
        vec![name.to_string()]
    };
    dirs.iter().flat_map(|d| names.iter().map(move |n| d.join(n))).find(|p| p.is_file())
}

fn key_name(provider: &str) -> String {
    format!("ai/{provider}")
}

pub fn has_key(provider: &str) -> bool {
    Keychain.get(&key_name(provider)).is_some()
}

pub fn set_key(provider: &str, key: Option<&str>) -> GitResult<()> {
    match key.map(str::trim).filter(|k| !k.is_empty()) {
        Some(k) => Keychain.set(&key_name(provider), &Secret { access_token: k.into(), refresh_token: None, expires_at: None }),
        None => Keychain.delete(&key_name(provider)),
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AiStatus {
    pub claude: Option<String>,
    pub codex: Option<String>,
    pub anthropic_key: bool,
    pub openai_key: bool,
    /// The provider "auto" or the setting resolves to, if usable.
    pub active: Option<String>,
}

pub fn status(s: &Settings) -> AiStatus {
    let claude = find_cli("claude").map(|p| crate::platform::slash(&p));
    let codex = find_cli("codex").map(|p| crate::platform::slash(&p));
    let (a, o) = (has_key("anthropic"), has_key("openai"));
    let usable = |p: &str| match p {
        "claude" => claude.is_some(),
        "codex" => codex.is_some(),
        "anthropic" => a,
        "openai" => o,
        _ => false,
    };
    let active = if s.ai_provider.is_empty() || s.ai_provider == "auto" {
        ["claude", "codex", "anthropic", "openai"].into_iter().find(|p| usable(p)).map(str::to_string)
    } else {
        Some(s.ai_provider.clone()).filter(|p| usable(p))
    };
    AiStatus { claude, codex, anthropic_key: a, openai_key: o, active }
}

/// Run a child with `input` on stdin in an empty folder; give up after `secs`.
fn run_cli(mut cmd: Command, input: &str, secs: u64) -> GitResult<String> {
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| GitError::Failed(format!("Couldn't start the AI CLI: {e}")))?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(input.as_bytes());
    }
    let mut out = child.stdout.take().unwrap();
    let mut err = child.stderr.take().unwrap();
    let ro = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = std::io::Read::read_to_string(&mut out, &mut s);
        s
    });
    let re = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = std::io::Read::read_to_string(&mut err, &mut s);
        s
    });
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(secs);
    let status = loop {
        if let Some(st) = child.try_wait()? {
            break st;
        }
        if std::time::Instant::now() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err(GitError::Failed(format!("The AI took longer than {secs} seconds and was stopped.")));
        }
        std::thread::sleep(std::time::Duration::from_millis(150));
    };
    let (stdout, stderr) = (ro.join().unwrap_or_default(), re.join().unwrap_or_default());
    if !status.success() {
        let msg = stderr.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("no details").to_string();
        return Err(GitError::Failed(format!("The AI CLI failed: {msg}")));
    }
    Ok(stdout)
}

fn scratch_dir() -> GitResult<PathBuf> {
    let d = std::env::temp_dir().join(format!("repodeck-ai-{}-{}", std::process::id(), crate::accounts::helper::now()));
    std::fs::create_dir_all(&d)?;
    Ok(d)
}

/// Codex features that could read files, run commands or reach the network. A
/// diff under review may try to talk the model into using them.
const CODEX_TOOLS: &[&str] = &[
    "shell_tool", "unified_exec", "apps", "plugins", "browser_use", "browser_use_external", "browser_use_full_cdp_access", "computer_use",
    "view_image", "web_search_request", "web_search_cached", "web_search_indexed_default",
];

/// Options that leave Codex nothing but text in, text out, as far as the
/// installed version knows them (it refuses names it doesn't know).
fn codex_without_tools(codex: &str) -> Vec<String> {
    let ask = |args: &[&str]| {
        let mut c = Command::new(codex);
        crate::platform::quiet(&mut c);
        c.args(args).stdin(Stdio::null()).output().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default()
    };
    codex_options(&ask(&["features", "list"]), &ask(&["exec", "--help"]))
}

fn codex_options(features: &str, help: &str) -> Vec<String> {
    let mut out = vec![];
    if help.contains("--ignore-user-config") {
        out.push("--ignore-user-config".to_string()); // the user's MCP servers run outside the sandbox
    }
    for l in features.lines() {
        let name = l.split_whitespace().next().unwrap_or_default();
        if CODEX_TOOLS.contains(&name) && !l.contains("removed") {
            out.extend(["--disable".to_string(), name.to_string()]);
        }
    }
    out
}

/// Ask the configured model. Returns (answer, provider used).
pub fn complete(s: &Settings, prompt: &str) -> GitResult<(String, String)> {
    let st = status(s);
    let provider = st.active.clone().ok_or_else(|| {
        GitError::Failed("No AI is set up. Install Claude Code or Codex, or add an API key in Settings → AI.".into())
    })?;
    let model = s.ai_model.trim();
    let answer = match provider.as_str() {
        "claude" => {
            let dir = scratch_dir()?;
            let mut cmd = Command::new(st.claude.clone().unwrap_or_default());
            crate::platform::quiet(&mut cmd);
            // text in, text out: no tools, no MCP servers, no user settings or hooks, nothing saved
            cmd.current_dir(&dir).args([
                "-p", "--tools", "", "--no-session-persistence", "--strict-mcp-config", "--setting-sources", "", "--output-format",
                "text",
            ]);
            if !model.is_empty() {
                cmd.args(["--model", model]);
            }
            let r = run_cli(cmd, prompt, 300);
            let _ = std::fs::remove_dir_all(&dir);
            r?
        }
        "codex" => {
            let dir = scratch_dir()?;
            let out = dir.join("answer.txt");
            let codex = st.codex.clone().unwrap_or_default();
            let mut cmd = Command::new(&codex);
            crate::platform::quiet(&mut cmd);
            cmd.current_dir(&dir).arg("exec").args(codex_without_tools(&codex)).args(["--sandbox", "read-only", "--skip-git-repo-check", "--ephemeral", "-C"]).arg(&dir).arg("-o").arg(&out);
            if !model.is_empty() {
                cmd.args(["-m", model]);
            }
            cmd.arg("-");
            let r = run_cli(cmd, prompt, 300).and_then(|_| Ok(std::fs::read_to_string(&out)?));
            let _ = std::fs::remove_dir_all(&dir);
            r?
        }
        "anthropic" => {
            let key = Keychain.get(&key_name("anthropic")).map(|s| s.access_token).unwrap_or_default();
            let body = serde_json::json!({
                "model": if model.is_empty() { ANTHROPIC_DEFAULT_MODEL } else { model },
                "max_tokens": 4096,
                "messages": [{ "role": "user", "content": prompt }]
            });
            let (code, v) = crate::accounts::providers::post_json(
                "https://api.anthropic.com/v1/messages",
                &[("x-api-key", &key), ("anthropic-version", "2023-06-01")],
                &body,
            )?;
            let v = api_ok(code, v)?;
            v.pointer("/content/0/text").and_then(|t| t.as_str()).unwrap_or_default().to_string()
        }
        "openai" => {
            if model.is_empty() {
                return Err(GitError::Failed("Set the OpenAI model to use in Settings → AI.".into()));
            }
            let key = Keychain.get(&key_name("openai")).map(|s| s.access_token).unwrap_or_default();
            let auth = format!("Bearer {key}");
            let body = serde_json::json!({ "model": model, "messages": [{ "role": "user", "content": prompt }] });
            let (code, v) =
                crate::accounts::providers::post_json("https://api.openai.com/v1/chat/completions", &[("Authorization", &auth)], &body)?;
            let v = api_ok(code, v)?;
            v.pointer("/choices/0/message/content").and_then(|t| t.as_str()).unwrap_or_default().to_string()
        }
        other => return Err(GitError::Failed(format!("Unknown AI provider {other}."))),
    };
    if answer.trim().is_empty() {
        return Err(GitError::Failed("The AI gave an empty answer.".into()));
    }
    Ok((answer, provider))
}

fn api_ok(code: u16, v: serde_json::Value) -> GitResult<serde_json::Value> {
    if (200..300).contains(&code) {
        return Ok(v);
    }
    let msg = v.pointer("/error/message").and_then(|m| m.as_str()).unwrap_or("no details");
    Err(GitError::Failed(format!("The AI API answered {code}: {msg}")))
}

// ---------------------------------------------------------------- tasks

const DIFF_BUDGET: usize = 60_000;

/// AI is on unless the repo's profile switched it off.
fn allowed(s: &Settings, repo: &str) -> GitResult<()> {
    let profile = crate::status::account_profile(repo).unwrap_or_default();
    if s.ai_off_profiles.iter().any(|p| !profile.is_empty() && crate::manage::same_profile(p, &profile)) {
        return Err(GitError::Failed("AI is off for this repo's profile (Settings → AI).".into()));
    }
    Ok(())
}

fn history(repo: &str, n: usize) -> String {
    let fmt = "--format=%B%x1e";
    git::run(repo, &["log", &format!("-{n}"), fmt])
        .unwrap_or_default()
        .split('\u{1e}')
        .map(str::trim)
        .filter(|m| !m.is_empty())
        .collect::<Vec<_>>()
        .join("\n---\n")
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Sent {
    pub provider: String,
    pub files: Vec<String>,
    pub excluded: Vec<String>,
    pub skipped: Vec<String>,
    pub truncated: bool,
}

impl Sent {
    fn of(provider: String, f: Filtered) -> Sent {
        Sent { provider, files: f.sent, excluded: f.excluded, skipped: f.skipped, truncated: f.truncated }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Drafted {
    pub title: String,
    pub body: String,
    pub sent: Sent,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Review {
    pub findings: Vec<Finding>,
    pub sent: Sent,
}

const NO_AI_MARKS: &str = "Do not add code fences, emoji, a Co-Authored-By line, or any mention of AI or of who wrote it.";

pub fn commit_message(s: &Settings, repo: &str) -> GitResult<Drafted> {
    allowed(s, repo)?;
    let diff = git::run_looking(repo, "diff", &["--cached", "--no-color"])?;
    if diff.trim().is_empty() {
        return Err(GitError::Failed("Stage some changes first.".into()));
    }
    let f = filter_diff(&diff, &s.ai_excludes, DIFF_BUDGET);
    let stat = git::run_looking(repo, "diff", &["--cached", "--stat", "--no-color"]).unwrap_or_default();
    let branch = git::run(repo, &["rev-parse", "--abbrev-ref", "HEAD"]).unwrap_or_default();
    let prompt = format!(
        "Write the git commit message for the staged changes below.\n\
Match this repository's own style shown under HISTORY: its language, prefixes (e.g. feat:, fix:), tense and capitalisation.\n\
Output only the message: a summary line under 72 characters, then, when it helps, a blank line and a short body wrapped at 72 that says why. {NO_AI_MARKS}\n\n\
BRANCH: {}\n\nHISTORY (newest first, separated by ---):\n{}\n\nSTAGED FILES:\n{}\nSTAGED DIFF{}:\n{}",
        branch.trim(),
        history(repo, 15),
        stat,
        if f.truncated { " (cut to fit)" } else { "" },
        f.text
    );
    let (out, provider) = complete(s, &prompt)?;
    let (title, body) = parse_message(&out);
    Ok(Drafted { title, body, sent: Sent::of(provider, f) })
}

/// A new message for an existing commit, from what it changed.
pub fn message_for_commit(s: &Settings, repo: &str, sha: &str) -> GitResult<Drafted> {
    allowed(s, repo)?;
    let diff = git::run_looking(repo, "show", &["--format=", "--no-color", "--first-parent", sha])?;
    let f = filter_diff(&diff, &s.ai_excludes, DIFF_BUDGET);
    let current = git::run(repo, &["log", "-1", "--format=%B", sha]).unwrap_or_default();
    let stat = git::run_looking(repo, "show", &["--format=", "--stat", "--no-color", "--first-parent", sha]).unwrap_or_default();
    let prompt = format!(
        "Rewrite the message of this existing git commit so it describes what the change does and why.\n\
Match this repository's own style shown under HISTORY: its language, prefixes (e.g. feat:, fix:), tense and capitalisation.\n\
Output only the message: a summary line under 72 characters, then, when it helps, a blank line and a short body wrapped at 72. {NO_AI_MARKS}\n\n\
CURRENT MESSAGE:\n{}\n\nHISTORY (newest first, separated by ---):\n{}\n\nFILES:\n{}\nDIFF{}:\n{}",
        current.trim(),
        history(repo, 15),
        stat,
        if f.truncated { " (cut to fit)" } else { "" },
        f.text
    );
    let (out, provider) = complete(s, &prompt)?;
    let (title, body) = parse_message(&out);
    Ok(Drafted { title, body, sent: Sent::of(provider, f) })
}

fn pr_template(repo: &str) -> Option<String> {
    let names = [
        ".github/pull_request_template.md",
        ".github/PULL_REQUEST_TEMPLATE.md",
        "pull_request_template.md",
        "PULL_REQUEST_TEMPLATE.md",
        "docs/pull_request_template.md",
    ];
    names.iter().find_map(|n| read_inside(repo, n))
}

/// A text file that really is in the repo. A link could lead to the user's
/// private files, whose text would go to the AI and into the pull request.
fn read_inside(repo: &str, name: &str) -> Option<String> {
    let root = std::fs::canonicalize(repo).ok()?;
    let file = root.join(name);
    // no link anywhere on the way: the real path is the plain one (case aside, for macOS and Windows)
    let real = std::fs::canonicalize(&file).ok()?;
    let plain = real.to_string_lossy().to_lowercase() == file.to_string_lossy().to_lowercase();
    let m = std::fs::symlink_metadata(&file).ok()?;
    (plain && m.is_file() && m.len() <= 64 * 1024).then(|| std::fs::read_to_string(&real).ok()).flatten()
}

/// A ref to compare against: origin/<b> when it exists, else <b>.
fn as_ref(repo: &str, b: &str) -> String {
    let b = b.strip_prefix("origin/").unwrap_or(b);
    let remote = format!("origin/{b}");
    if git::succeeds(repo, &["rev-parse", "--verify", "--quiet", &remote]) { remote } else { b.to_string() }
}

pub fn pr_text(s: &Settings, repo: &str, base: &str, head: &str) -> GitResult<Drafted> {
    allowed(s, repo)?;
    let (b, h) = (as_ref(repo, base), {
        let local = head.strip_prefix("origin/").unwrap_or(head);
        if git::succeeds(repo, &["rev-parse", "--verify", "--quiet", &format!("refs/heads/{local}")]) { local.to_string() } else { as_ref(repo, head) }
    });
    let range = format!("{b}...{h}");
    let commits = git::run(repo, &["log", "--no-color", "--format=%s%n%b%x1e", &format!("{b}..{h}")])?;
    if commits.trim().is_empty() {
        return Err(GitError::Failed(format!("{h} has no commits that {b} doesn't have.")));
    }
    let diff = git::run_looking(repo, "diff", &["--no-color", &range])?;
    let f = filter_diff(&diff, &s.ai_excludes, DIFF_BUDGET);
    let stat = git::run_looking(repo, "diff", &["--stat", "--no-color", &range]).unwrap_or_default();
    let template = pr_template(repo).map(|t| format!("\nTEMPLATE (fill its sections, keep its headings):\n{t}\n")).unwrap_or_default();
    let prompt = format!(
        "Write the title and description of a pull request that merges {h} into {b}.\n\
Write in the language the commits use. Keep it short and concrete: what changes and why, and anything a reviewer must know.\n\
Output exactly: a first line `Title: <title under 72 characters>`, a blank line, then the description in Markdown.\n\
Do not include a Test Plan or testing-steps section. {NO_AI_MARKS}\n{template}\n\
COMMITS:\n{}\n\nFILES:\n{}\nDIFF{}:\n{}",
        commits.replace('\u{1e}', "\n"),
        stat,
        if f.truncated { " (cut to fit)" } else { "" },
        f.text
    );
    let (out, provider) = complete(s, &prompt)?;
    let (title, body) = parse_pr(&out);
    Ok(Drafted { title, body, sent: Sent::of(provider, f) })
}

fn review(s: &Settings, repo: &str, diff: &str, what: &str) -> GitResult<Review> {
    let f = filter_diff(diff, &s.ai_excludes, DIFF_BUDGET);
    if f.sent.is_empty() {
        return Err(GitError::Failed("Nothing to review (or every file is excluded).".into()));
    }
    let prompt = format!(
        "Review {what} as a careful senior engineer. Report only real problems: bugs, security holes, data loss, \
race conditions, broken edge cases, wrong error handling, and clearly misleading code. No style nits, no praise.\n\
Write in the language this repository's commit messages use (HISTORY below).\n\
Output ONLY a JSON array; each item: {{\"severity\": \"high\"|\"medium\"|\"low\", \"file\": path, \"line\": line number in the new file or null, \
\"title\": short summary, \"detail\": what goes wrong, when, and how to fix it}}. Output [] when there is nothing to report.\n\n\
HISTORY:\n{}\n\nDIFF{}:\n{}",
        history(repo, 5),
        if f.truncated { " (cut to fit)" } else { "" },
        f.text
    );
    let (out, provider) = complete(s, &prompt)?;
    let findings = parse_review(&out).map_err(GitError::Failed)?;
    Ok(Review { findings, sent: Sent::of(provider, f) })
}

pub fn review_staged(s: &Settings, repo: &str) -> GitResult<Review> {
    allowed(s, repo)?;
    let diff = git::run_looking(repo, "diff", &["--cached", "--no-color"])?;
    if diff.trim().is_empty() {
        return Err(GitError::Failed("Stage some changes first.".into()));
    }
    review(s, repo, &diff, "the staged changes below")
}

pub fn review_pull(s: &Settings, repo: &str, number: u64) -> GitResult<Review> {
    allowed(s, repo)?;
    let diff = crate::pulls::diff(repo, number)?;
    review(s, repo, &diff, &format!("pull request #{number} (its diff is below)"))
}

/// One short round trip to check the setup.
pub fn test(s: &Settings) -> GitResult<String> {
    let (out, provider) = complete(s, "Reply with exactly the word: ok")?;
    Ok(format!("{provider}: {}", out.trim()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const DIFF: &str = "diff --git a/src/app.rs b/src/app.rs\nindex 1..2 100644\n--- a/src/app.rs\n+++ b/src/app.rs\n@@ -1 +1 @@\n-old\n+new\n\
diff --git a/.env.local b/.env.local\nindex 1..2 100644\n--- a/.env.local\n+++ b/.env.local\n@@ -1 +1 @@\n-KEY=1\n+KEY=2\n\
diff --git a/certs/server.pem b/certs/server.pem\nnew file mode 100644\n--- /dev/null\n+++ b/certs/server.pem\n@@ -0,0 +1 @@\n+-----BEGIN\n";

    #[test]
    fn secrets_files_never_leave_the_machine() {
        let d = filter_diff(DIFF, &[], 100_000);
        assert_eq!(d.sent, vec!["src/app.rs"]);
        assert_eq!(d.excluded, vec![".env.local", "certs/server.pem"]);
        assert!(!d.text.contains("KEY=") && !d.text.contains("BEGIN"));
        assert!(d.text.contains("+new"));
    }

    #[test]
    fn user_patterns_exclude_more() {
        let d = filter_diff(DIFF, &["src/*.rs".into()], 100_000);
        assert!(d.sent.is_empty());
        assert!(d.excluded.contains(&"src/app.rs".to_string()));
    }

    #[test]
    fn big_diffs_are_cut_and_say_so() {
        let big = format!("diff --git a/a.txt b/a.txt\n--- a/a.txt\n+++ b/a.txt\n@@ -1 +1 @@\n{}", "+x\n".repeat(5000));
        let d = filter_diff(&big, &[], 2_000);
        assert!(d.text.len() < 2_600, "{}", d.text.len());
        assert!(d.truncated);
        assert!(d.text.contains("[diff cut"));
    }

    #[test]
    fn globs_match_names_and_paths() {
        assert!(glob("*.pem", "certs/server.pem"));
        assert!(glob(".env*", "app/.env.production"));
        assert!(glob("src/*.rs", "src/app.rs"));
        assert!(!glob("src/*.rs", "src/a/b.rs"));
        assert!(glob("id_rsa*", "keys/id_rsa.pub"));
        assert!(!glob("*.key", "keyboard.rs"));
    }

    #[test]
    fn a_renamed_secret_is_still_kept_back() {
        let d = "diff --git a/.env b/env.txt\nsimilarity index 90%\nrename from .env\nrename to env.txt\n--- a/.env\n+++ b/env.txt\n@@ -1 +1 @@\n-K=1\n+K=2\n";
        let f = filter_diff(d, &[], 100_000);
        assert!(f.sent.is_empty() && !f.text.contains("K="), "{f:?}");
    }

    #[test]
    fn quoted_paths_are_read_and_unparsable_ones_kept_back() {
        let d = "diff --git \"a/my keys/x.pem\" \"b/my keys/x.pem\"\nnew file mode 100644\n--- /dev/null\n+++ \"b/my keys/x.pem\"\n@@ -0,0 +1 @@\n+-----BEGIN\n\
diff --git a/ok.rs b/ok.rs\n--- a/ok.rs\n+++ b/ok.rs\n@@ -1 +1 @@\n-a\n+b\n";
        let f = filter_diff(d, &[], 100_000);
        assert_eq!(f.excluded, vec!["my keys/x.pem"]);
        assert_eq!(f.sent, vec!["ok.rs"]);
        assert!(!f.text.contains("BEGIN"));
        let weird = filter_diff("diff --git garbage\n+secret\n", &[], 100_000);
        assert!(weird.sent.is_empty() && !weird.text.contains("secret"));
    }

    #[test]
    fn folder_patterns_cover_the_whole_tree_at_any_depth() {
        assert!(glob("secrets/", "secrets/prod/db.yaml"));
        assert!(glob("secrets/**", "app/secrets/x"));
        assert!(glob("secrets/*", "app/secrets/x"));
        assert!(glob("**/*.sql", "db/migrations/1.sql"));
        assert!(glob("/config/*.yml", "config/a.yml"));
        assert!(!glob("/config/*.yml", "app/config/a.yml"), "a leading / anchors at the root");
        assert!(!glob("secrets/", "notsecrets/x"));
    }

    #[test]
    fn more_key_and_credential_files_are_built_in() {
        for p in ["id_ecdsa", "home/.ssh/id_dsa", ".git-credentials", ".aws/credentials", "prod.tfvars", ".htpasswd", "secrets.yaml"] {
            assert!(ALWAYS_EXCLUDED.iter().any(|g| glob(g, p)), "{p}");
        }
    }

    #[test]
    fn files_past_the_budget_are_named_not_dropped() {
        let many: String = (0..30).map(|i| format!("diff --git a/f{i}.txt b/f{i}.txt\n--- a/f{i}.txt\n+++ b/f{i}.txt\n@@ -1 +1 @@\n{}", "+x\n".repeat(300))).collect();
        let f = filter_diff(&many, &[], 3_000);
        assert_eq!(f.sent.len() + f.skipped.len(), 30, "{} sent {} skipped", f.sent.len(), f.skipped.len());
        assert!(!f.skipped.is_empty());
    }

    #[test]
    fn only_real_attribution_lines_and_a_wrapping_fence_are_removed() {
        let (s, b) = parse_message("chore: update deps\n\nMigrations generated with sqlx.\nCo-authored-by: Bot <b@x>");
        assert_eq!(s, "chore: update deps");
        assert_eq!(b, "Migrations generated with sqlx.");
        let (_, body) = parse_pr("Title: Docs\n\nRun:\n```sh\nmake\n```\n");
        assert!(body.contains("```sh") && body.contains("make"), "{body}");
    }

    #[test]
    fn commit_messages_come_back_clean() {
        let out = "```\nfeat: add login\n\nHandles the OAuth callback.\n\nCo-Authored-By: Claude <noreply@anthropic.com>\n🤖 Generated with Claude Code\n```";
        assert_eq!(parse_message(out), ("feat: add login".to_string(), "Handles the OAuth callback.".to_string()));
        assert_eq!(parse_message("fix: typo"), ("fix: typo".to_string(), String::new()));
    }

    #[test]
    fn codex_gets_no_tools() {
        let features = "apps                stable        true\nshell_tool          stable        true\nunified_exec_zsh_fork  removed  false\nunified_exec  stable  true\nsome_new_thing  stable  true\nweb_search_request  removed  false\n";
        assert_eq!(codex_options(features, "  --ignore-user-config"), ["--ignore-user-config", "--disable", "apps", "--disable", "shell_tool", "--disable", "unified_exec"]);
        assert!(codex_options("", "").is_empty(), "an old version that knows none of this");
    }

    #[cfg(unix)]
    #[test]
    fn a_template_that_is_a_link_is_not_read() {
        let base = crate::profiles::testutil::home();
        let repo = base.join("r");
        std::fs::create_dir_all(repo.join(".github")).unwrap();
        std::fs::create_dir_all(base.join("private")).unwrap();
        std::fs::write(base.join("private/pull_request_template.md"), "SECRET").unwrap();
        let t = repo.join(".github/pull_request_template.md");
        std::os::unix::fs::symlink(base.join("private/pull_request_template.md"), &t).unwrap();
        assert_eq!(pr_template(&repo.to_string_lossy()), None);
        std::os::unix::fs::symlink(base.join("private"), repo.join("docs")).unwrap();
        assert_eq!(pr_template(&repo.to_string_lossy()), None, "nor through a linked folder");
        std::fs::remove_file(&t).unwrap();
        std::fs::write(&t, "## Summary").unwrap();
        assert_eq!(pr_template(&repo.to_string_lossy()).as_deref(), Some("## Summary"));
    }

    #[test]
    fn review_findings_parse_from_json_inside_text() {
        let out = "Here you go:\n```json\n[{\"severity\":\"high\",\"file\":\"src/a.rs\",\"line\":12,\"title\":\"Unchecked unwrap\",\"detail\":\"Panics on empty input.\"},{\"severity\":\"low\",\"file\":\"b.ts\",\"title\":\"Name\",\"detail\":\"x\"}]\n```";
        let f = parse_review(out).unwrap();
        assert_eq!(f.len(), 2);
        assert_eq!((f[0].severity.as_str(), f[0].line), ("high", Some(12)));
        assert_eq!(f[1].line, None);
        assert_eq!(parse_review("[]").unwrap().len(), 0);
        assert!(parse_review("no json here").is_err());
    }

    #[test]
    fn pr_text_has_no_test_plan_or_attribution() {
        let out = "Title: Add login\n\n## Summary\nAdds OAuth.\n\n## Test Plan\n- run it\n\nGenerated with Claude Code";
        let (t, b) = parse_pr(out);
        assert_eq!(t, "Add login");
        assert!(b.contains("Adds OAuth."));
        assert!(!b.contains("Test Plan") && !b.contains("run it") && !b.contains("Generated"));
    }
}
