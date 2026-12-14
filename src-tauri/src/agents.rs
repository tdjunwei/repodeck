//! Coding agents (Claude Code, Codex) working in a repo's worktrees: found from
//! their session files and running processes, started in the user's terminal.
//! Read-only towards the agents: RepoDeck never writes into their sessions.

use crate::git::{GitError, GitResult};
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Sessions untouched for longer than this are not shown.
const RECENT: Duration = Duration::from_secs(12 * 3600);
/// A tool call with no answer for this long while the agent runs is probably
/// waiting for the user to approve it.
const APPROVAL_AFTER: u64 = 20;
const TAIL: u64 = 256 * 1024;
const HEAD: u64 = 64 * 1024;

#[derive(Debug, Clone, Copy, Serialize, serde::Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "lowercase")]
pub enum Tool {
    Claude,
    Codex,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum State {
    /// Thinking or running tools.
    Working,
    /// A tool call has waited a while: likely an approval prompt.
    Approval,
    /// Finished its turn: the user's move.
    Waiting,
    /// No agent process is running for it.
    Ended,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub tool: Tool,
    pub id: String,
    pub cwd: String,
    /// The first thing the user asked, shortened.
    pub title: String,
    pub state: State,
    /// Unix seconds of the last activity.
    pub updated: u64,
    pub running: bool,
}

/// What the end of a session file says, before knowing whether it still runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parsed {
    pub id: String,
    pub cwd: String,
    pub title: String,
    /// The last word was the agent's: finished its turn.
    pub turn_done: bool,
    /// The last thing was a tool call still waiting for its result.
    pub pending_tool: bool,
}

fn shorten(s: &str) -> String {
    let one: String = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if one.chars().count() > 90 {
        format!("{}…", one.chars().take(89).collect::<String>())
    } else {
        one
    }
}

fn text_of(content: &Value) -> Option<String> {
    match content {
        Value::String(s) => Some(s.clone()),
        Value::Array(parts) => parts.iter().find_map(|p| {
            (p.get("type").and_then(Value::as_str) == Some("text")).then(|| p.get("text").and_then(Value::as_str).map(str::to_string)).flatten()
        }),
        _ => None,
    }
}

/// A user line that is a real prompt (not a tool result, command output or system note).
fn claude_prompt(v: &Value) -> Option<String> {
    if v.get("type").and_then(Value::as_str) != Some("user") || v.get("isMeta").and_then(Value::as_bool) == Some(true) {
        return None;
    }
    let t = text_of(v.pointer("/message/content")?)?;
    let t = t.trim();
    (!t.is_empty() && !t.starts_with('<')).then(|| shorten(t))
}

/// Claude Code: ~/.claude/projects/*/<session>.jsonl, one JSON object a line.
pub fn parse_claude(head: &str, tail: &str, id: &str) -> Option<Parsed> {
    let lines = |s: &str| s.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()).collect::<Vec<_>>();
    let tail_v = lines(tail);
    let main: Vec<&Value> = tail_v.iter().filter(|v| v.get("isSidechain").and_then(Value::as_bool) != Some(true)).collect();
    let cwd = main.iter().rev().find_map(|v| v.get("cwd").and_then(Value::as_str))?.to_string();
    let last = main.iter().rev().find(|v| matches!(v.get("type").and_then(Value::as_str), Some("user" | "assistant")))?;
    let (turn_done, pending_tool) = if last.get("type").and_then(Value::as_str) == Some("assistant") {
        let stop = last.pointer("/message/stop_reason").and_then(Value::as_str);
        let calls_tool = last.pointer("/message/content").and_then(Value::as_array).is_some_and(|c| c.iter().any(|p| p.get("type").and_then(Value::as_str) == Some("tool_use")));
        (stop == Some("end_turn") || (stop.is_none() && !calls_tool), calls_tool || stop == Some("tool_use"))
    } else {
        (false, false)
    };
    let title = lines(head).iter().find_map(claude_prompt).or_else(|| main.iter().find_map(|v| claude_prompt(v))).unwrap_or_default();
    Some(Parsed { id: id.to_string(), cwd, title, turn_done, pending_tool })
}

/// Codex: ~/.codex/sessions/YYYY/MM/DD/rollout-*.jsonl; the first line names the folder.
pub fn parse_codex(head: &str, tail: &str) -> Option<Parsed> {
    let first: Value = serde_json::from_str(head.lines().next()?).ok()?;
    let meta = first.get("payload")?;
    let cwd = meta.get("cwd")?.as_str()?.to_string();
    let id = meta.get("id").or_else(|| meta.get("session_id")).and_then(Value::as_str).unwrap_or_default().to_string();
    let events: Vec<Value> = tail.lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
    let kind = |v: &Value| v.pointer("/payload/type").and_then(Value::as_str).map(str::to_string);
    let last_event = events.iter().rev().filter(|v| v.get("type").and_then(Value::as_str) == Some("event_msg")).find_map(|v| {
        let k = kind(v)?;
        (k != "token_count").then_some(k)
    });
    let turn_done = matches!(last_event.as_deref(), Some("task_complete" | "turn_aborted") | None);
    let pending_tool = matches!(last_event.as_deref(), Some("exec_approval_request" | "apply_patch_approval_request"));
    let prompt = |v: &Value| {
        (v.get("type").and_then(Value::as_str) == Some("event_msg") && kind(v).as_deref() == Some("user_message"))
            .then(|| v.pointer("/payload/message").and_then(Value::as_str).map(shorten))
            .flatten()
    };
    let head_v: Vec<Value> = head.lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
    let title = head_v.iter().find_map(prompt).or_else(|| events.iter().find_map(prompt)).unwrap_or_default();
    Some(Parsed { id, cwd, title, turn_done, pending_tool })
}

/// The state shown, from what the file says, whether the agent runs, and how long it's been quiet.
pub fn state_of(p: &Parsed, running: bool, quiet_secs: u64) -> State {
    if !running {
        State::Ended
    } else if p.turn_done {
        State::Waiting
    } else if p.pending_tool && quiet_secs >= APPROVAL_AFTER {
        State::Approval
    } else {
        State::Working
    }
}

fn read_ends(path: &Path, len: u64) -> Option<(String, String)> {
    let mut f = std::fs::File::open(path).ok()?;
    let mut head = vec![0; HEAD.min(len) as usize];
    f.read_exact(&mut head).ok()?;
    let start = len.saturating_sub(TAIL);
    f.seek(SeekFrom::Start(start)).ok()?;
    let mut tail = Vec::new();
    f.read_to_end(&mut tail).ok()?;
    let mut tail = String::from_utf8_lossy(&tail).to_string();
    if start > 0 {
        // the first line is cut: drop it
        tail = tail.split_once('\n').map(|(_, r)| r.to_string()).unwrap_or_default();
    }
    Some((String::from_utf8_lossy(&head).to_string(), tail))
}

/// Parsed files, kept while their size and time stay the same.
type Cached = (u64, SystemTime, Tool, Option<Parsed>);
static CACHE: Mutex<Option<HashMap<PathBuf, Cached>>> = Mutex::new(None);

fn recent_files(dir: &Path, depth: usize, out: &mut Vec<(PathBuf, std::fs::Metadata)>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let now = SystemTime::now();
    for e in rd.flatten() {
        let Ok(m) = e.metadata() else { continue };
        let p = e.path();
        if m.is_dir() && depth > 0 {
            // skip folders untouched for long (Codex keeps one per day)
            if m.modified().ok().and_then(|t| now.duration_since(t).ok()).is_some_and(|d| d > RECENT * 2) {
                continue;
            }
            recent_files(&p, depth - 1, out);
        } else if m.is_file()
            && p.extension().and_then(|x| x.to_str()) == Some("jsonl")
            && m.modified().ok().and_then(|t| now.duration_since(t).ok()).is_some_and(|d| d <= RECENT)
        {
            out.push((p, m));
        }
    }
}

fn parsed_sessions() -> Vec<(Tool, Parsed, SystemTime)> {
    let home = crate::platform::home_dir();
    let mut files = vec![];
    let mut claude = vec![];
    recent_files(&home.join(".claude/projects"), 1, &mut claude);
    files.extend(claude.into_iter().map(|(p, m)| (Tool::Claude, p, m)));
    let mut codex = vec![];
    recent_files(&home.join(".codex/sessions"), 4, &mut codex);
    files.extend(codex.into_iter().map(|(p, m)| (Tool::Codex, p, m)));

    let mut guard = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let cache = guard.get_or_insert_with(HashMap::new);
    let mut out = vec![];
    for (tool, path, meta) in files {
        let (len, time) = (meta.len(), meta.modified().unwrap_or(UNIX_EPOCH));
        let hit = cache.get(&path).filter(|c| c.0 == len && c.1 == time).map(|c| c.3.clone());
        let parsed = hit.unwrap_or_else(|| {
            let p = read_ends(&path, len).and_then(|(h, t)| match tool {
                Tool::Claude => parse_claude(&h, &t, path.file_stem().and_then(|s| s.to_str()).unwrap_or_default()),
                Tool::Codex => parse_codex(&h, &t),
            });
            cache.insert(path.clone(), (len, time, tool, p.clone()));
            p
        });
        if let Some(p) = parsed {
            out.push((tool, p, time));
        }
    }
    out
}

/// Running agent processes and their working folders, or None where they
/// can't be listed (Windows, no lsof).
fn running() -> Option<Vec<(Tool, String)>> {
    if cfg!(windows) {
        return None;
    }
    let o = std::process::Command::new("lsof").args(["-a", "-d", "cwd", "-c", "claude", "-c", "codex", "-Fcn"]).output().ok()?;
    let mut out = vec![];
    let mut tool = None;
    for l in String::from_utf8_lossy(&o.stdout).lines() {
        if let Some(c) = l.strip_prefix('c') {
            tool = match c {
                "claude" => Some(Tool::Claude),
                "codex" => Some(Tool::Codex),
                _ => None,
            };
        } else if let (Some(n), Some(t)) = (l.strip_prefix('n'), tool) {
            out.push((t, n.to_string()));
        }
    }
    Some(out)
}

/// Without a process list, a session counts as running while it was active lately.
const ACTIVE_WITHOUT_PROCESSES: u64 = 600;

/// The folder in `roots` that `cwd` is in (the deepest one), if any.
pub fn owner<'a>(cwd: &str, roots: &'a [String]) -> Option<&'a String> {
    let norm = |s: &str| s.trim_end_matches('/').to_string();
    let c = norm(cwd);
    roots.iter().filter(|r| {
        let r = norm(r);
        c == r || c.starts_with(&format!("{r}/"))
    }).max_by_key(|r| r.len())
}

/// Recent agent sessions in any of `roots` (a repo's worktrees), newest first.
/// A running process marks the newest session of its tool in its folder as running.
pub fn sessions(roots: &[String]) -> Vec<Session> {
    let now = SystemTime::now();
    let procs = running();
    let mut list: Vec<(Tool, Parsed, SystemTime)> = parsed_sessions().into_iter().filter(|(_, p, _)| owner(&p.cwd, roots).is_some()).collect();
    list.sort_by_key(|x| std::cmp::Reverse(x.2));
    let mut claimed: Vec<(Tool, String)> = vec![];
    let mut out = vec![];
    for (tool, p, time) in list {
        let key = (tool, p.cwd.trim_end_matches('/').to_string());
        let quiet = now.duration_since(time).map(|d| d.as_secs()).unwrap_or(0);
        let running = match &procs {
            Some(procs) => {
                let alive = procs.iter().filter(|(t, c)| *t == tool && c.trim_end_matches('/') == key.1).count();
                let taken = claimed.iter().filter(|k| **k == key).count();
                taken < alive
            }
            None => quiet < ACTIVE_WITHOUT_PROCESSES,
        };
        if running {
            claimed.push(key);
        }
        out.push(Session {
            tool,
            id: p.id.clone(),
            cwd: p.cwd.clone(),
            title: p.title.clone(),
            state: state_of(&p, running, quiet),
            updated: time.duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0),
            running,
        });
    }
    out
}

/// The shell line that starts (or resumes) an agent.
pub fn command_line(tool: Tool, resume: Option<&str>) -> GitResult<String> {
    let name = match tool {
        Tool::Claude => "claude",
        Tool::Codex => "codex",
    };
    let bin = crate::ai::find_cli(name).ok_or_else(|| GitError::Failed(format!("{name} is not installed (or not on PATH).")))?;
    let q = |s: &str| if cfg!(windows) { format!("\"{s}\"") } else { format!("'{}'", s.replace('\'', "'\\''")) };
    let mut line = q(&bin.to_string_lossy());
    if let Some(id) = resume.filter(|s| !s.is_empty()) {
        if !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
            return Err(GitError::Failed("Not a session id.".into()));
        }
        line += match tool {
            Tool::Claude => " --resume ",
            Tool::Codex => " resume ",
        };
        line += id;
    }
    Ok(line)
}

/// Open the user's terminal in `dir` running the agent.
pub fn start(dir: &str, tool: Tool, resume: Option<&str>) -> GitResult<()> {
    let line = command_line(tool, resume)?;
    crate::platform::run_in_terminal(dir, &line).map_err(|e| GitError::Failed(format!("Opening the terminal: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn l(v: Value) -> String {
        v.to_string() + "\n"
    }

    #[test]
    fn claude_states_from_the_last_word() {
        let head = l(json!({"type": "user", "cwd": "/w/app", "message": {"role": "user", "content": "<command-name>/clear</command-name>"}}))
            + &l(json!({"type": "user", "cwd": "/w/app", "message": {"role": "user", "content": "Fix the login\nbug please"}}));
        let thinking = l(json!({"type": "user", "cwd": "/w/app", "message": {"content": [{"type": "tool_result"}]}}));
        let done = l(json!({"type": "assistant", "cwd": "/w/app", "message": {"stop_reason": "end_turn", "content": [{"type": "text", "text": "Done."}]}}));
        let tool = l(json!({"type": "assistant", "cwd": "/w/app/src", "message": {"stop_reason": "tool_use", "content": [{"type": "tool_use"}]}}));
        let side = l(json!({"type": "assistant", "isSidechain": true, "cwd": "/w/app", "message": {"stop_reason": "end_turn", "content": []}}));

        let p = parse_claude(&head, &thinking, "s1").unwrap();
        assert_eq!((p.title.as_str(), p.turn_done, p.pending_tool), ("Fix the login bug please", false, false));
        assert!(parse_claude(&head, &done, "s1").unwrap().turn_done);
        let t = parse_claude(&head, &(tool.clone() + &side), "s1").unwrap();
        assert!(t.pending_tool && !t.turn_done, "a subagent's line doesn't count for the main session");
        assert_eq!(t.cwd, "/w/app/src");

        assert_eq!(state_of(&t, true, 3), State::Working);
        assert_eq!(state_of(&t, true, 60), State::Approval);
        assert_eq!(state_of(&parse_claude(&head, &done, "s1").unwrap(), true, 999), State::Waiting);
        assert_eq!(state_of(&t, false, 3), State::Ended);
    }

    #[test]
    fn codex_states_from_its_events() {
        let head = l(json!({"type": "session_meta", "payload": {"id": "abc-1", "cwd": "/w/app"}}))
            + &l(json!({"type": "event_msg", "payload": {"type": "user_message", "message": "Add tests"}}));
        let working = l(json!({"type": "event_msg", "payload": {"type": "task_started"}})) + &l(json!({"type": "event_msg", "payload": {"type": "token_count"}}));
        let done = l(json!({"type": "event_msg", "payload": {"type": "task_complete"}}));
        let approve = l(json!({"type": "event_msg", "payload": {"type": "exec_approval_request"}}));
        let p = parse_codex(&head, &working).unwrap();
        assert_eq!((p.id.as_str(), p.cwd.as_str(), p.title.as_str(), p.turn_done), ("abc-1", "/w/app", "Add tests", false));
        assert!(parse_codex(&head, &done).unwrap().turn_done);
        assert!(parse_codex(&head, &approve).unwrap().pending_tool);
    }

    #[test]
    fn sessions_belong_to_the_deepest_worktree() {
        let roots = vec!["/w/app".to_string(), "/w/app/.claude/worktrees/x".to_string()];
        assert_eq!(owner("/w/app/src", &roots).map(String::as_str), Some("/w/app"));
        assert_eq!(owner("/w/app/.claude/worktrees/x/lib", &roots).map(String::as_str), Some("/w/app/.claude/worktrees/x"));
        assert_eq!(owner("/w/application", &roots), None, "a prefix of the name is not the folder");
    }

    #[test]
    fn resume_ids_are_checked() {
        assert!(command_line(Tool::Claude, Some("abc; rm -rf /")).is_err() || crate::ai::find_cli("claude").is_none());
    }
}
