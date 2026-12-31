//! Repo discovery, branches, diffs and the operations the UI can trigger.

use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};

use crate::git::{self, GitError, GitResult};

const EMPTY_TREE: &str = "4b825dc642cb6eb9a060e54bf8d69288fbee4904";
const MAX_DIFF_BYTES: usize = 1_500_000;
const MAX_NEW_FILE_BYTES: u64 = 20 << 20;
const SKIP_DIRS: &[&str] = &["node_modules", "vendor", "target", "dist", "build", "Library"];

// ---------------------------------------------------------------- discovery

/// Find git repos under `root`, at most `max_depth` levels down.
/// Hidden folders (including `.claude/worktrees`) are skipped, and we do not
/// descend into a repo once found.
pub fn scan(root: &str, max_depth: usize) -> Vec<String> {
    let mut found = Vec::new();
    walk(Path::new(root), 0, max_depth, &mut found);
    found.sort_by_key(|p| p.to_lowercase());
    found
}

fn walk(dir: &Path, depth: usize, max_depth: usize, found: &mut Vec<String>) {
    if dir.join(".git").exists() {
        found.push(crate::platform::slash(dir));
        return;
    }
    if depth >= max_depth {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let Ok(ft) = entry.file_type() else { continue };
        if !ft.is_dir() {
            continue; // symlinks are skipped too, avoiding loops
        }
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with('.') || SKIP_DIRS.contains(&name.as_ref()) {
            continue;
        }
        walk(&entry.path(), depth + 1, max_depth, found);
    }
}

// ---------------------------------------------------------------- branches

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Branch {
    /// Short name: "development" or "origin/development".
    pub name: String,
    pub remote: bool,
    pub sha: String,
    pub upstream: Option<String>,
    pub is_head: bool,
    /// e.g. "[ahead 1, behind 2]" or "[gone]".
    pub track: String,
}

pub fn branches(repo: &str) -> GitResult<Vec<Branch>> {
    let out = git::run(
        repo,
        &[
            "for-each-ref",
            "--format=%(refname)%1f%(objectname)%1f%(upstream:short)%1f%(HEAD)%1f%(upstream:track)",
            "refs/heads",
            "refs/remotes",
        ],
    )?;
    Ok(parse_branches(&out))
}

fn parse_branches(out: &str) -> Vec<Branch> {
    out.lines()
        .filter_map(|line| {
            let f: Vec<&str> = line.split('\u{1f}').collect();
            if f.len() < 5 {
                return None;
            }
            let (name, remote) = if let Some(n) = f[0].strip_prefix("refs/heads/") {
                (n.to_string(), false)
            } else if let Some(n) = f[0].strip_prefix("refs/remotes/") {
                if n.ends_with("/HEAD") {
                    return None;
                }
                (n.to_string(), true)
            } else {
                return None;
            };
            Some(Branch {
                name,
                remote,
                sha: f[1].to_string(),
                upstream: (!f[2].is_empty()).then(|| f[2].to_string()),
                is_head: f[3] == "*",
                track: f[4].to_string(),
            })
        })
        .collect()
}

// ---------------------------------------------------------------- diffs

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangedFile {
    pub status: String,
    pub path: String,
    pub orig: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommitDetail {
    pub sha: String,
    pub parents: Vec<String>,
    pub author: String,
    pub email: String,
    pub time: i64,
    pub message: String,
    pub files: Vec<ChangedFile>,
}

fn base_of(repo: &str, sha: &str) -> String {
    let first_parent = format!("{sha}^1");
    if git::succeeds(repo, &["rev-parse", "--verify", "--quiet", &first_parent]) {
        first_parent
    } else {
        EMPTY_TREE.to_string()
    }
}

/// The untracked-files commit of a stash (its third parent), when `sha` is a
/// stash saved with --include-untracked.
fn stash_untracked(repo: &str, sha: &str) -> Option<String> {
    let full = git::run(repo, &["rev-parse", "--verify", "--quiet", sha]).ok()?.trim().to_string();
    let stashes = git::run(repo, &["stash", "list", "--format=%H"]).ok()?;
    if !stashes.lines().any(|l| l.trim() == full) {
        return None;
    }
    let third = format!("{full}^3");
    git::succeeds(repo, &["rev-parse", "--verify", "--quiet", &third]).then_some(third)
}

pub fn commit_detail(repo: &str, sha: &str) -> GitResult<CommitDetail> {
    let meta = git::run(repo, &["show", "-s", "--format=%H%x00%P%x00%an%x00%ae%x00%at%x00%B", sha])?;
    let f: Vec<&str> = meta.splitn(6, '\0').collect();
    if f.len() < 6 {
        return Err(GitError::Failed(format!("unexpected output for {sha}")));
    }
    let base = base_of(repo, sha);
    let names = git::run_looking(repo, "diff", &["--name-status", "-z", "-M", &base, sha])?;
    let mut files = parse_name_status(&names);
    // a stash keeps the new files it saved in a commit of their own
    if let Some(u) = stash_untracked(repo, sha) {
        let added = git::run_looking(repo, "diff", &["--name-status", "-z", EMPTY_TREE, &u])?;
        files.extend(parse_name_status(&added).into_iter().filter(|f| !files.iter().any(|x| x.path == f.path)).collect::<Vec<_>>());
    }
    Ok(CommitDetail {
        sha: f[0].to_string(),
        parents: f[1].split_whitespace().map(str::to_string).collect(),
        author: f[2].to_string(),
        email: f[3].to_string(),
        time: f[4].trim().parse().unwrap_or(0),
        message: f[5].trim_end().to_string(),
        files,
    })
}

fn parse_name_status(raw: &str) -> Vec<ChangedFile> {
    let mut out = Vec::new();
    let mut t = raw.split('\0').filter(|s| !s.is_empty());
    while let Some(status) = t.next() {
        if status.starts_with('R') || status.starts_with('C') {
            let orig = t.next().map(str::to_string);
            if let Some(path) = t.next() {
                out.push(ChangedFile { status: status[..1].to_string(), path: path.into(), orig });
            }
        } else if let Some(path) = t.next() {
            out.push(ChangedFile { status: status.to_string(), path: path.into(), orig: None });
        }
    }
    out
}

fn cap(mut s: String) -> String {
    if s.len() > MAX_DIFF_BYTES {
        let mut cut = MAX_DIFF_BYTES;
        while !s.is_char_boundary(cut) {
            cut -= 1;
        }
        s.truncate(cut);
        s.push_str("\n\n… diff truncated (too large to show)\n");
    }
    s
}

/// Unified diff of one file in a commit (first-parent diff for merges).
pub fn commit_file_diff(repo: &str, sha: &str, path: &str, orig: Option<&str>) -> GitResult<String> {
    if let Some(u) = stash_untracked(repo, sha) {
        let ls = git::run(repo, &["--literal-pathspecs", "ls-tree", "--name-only", &u, "--", path]).unwrap_or_default();
        if !ls.trim().is_empty() {
            return git::run_looking_up_to(repo, "diff", &[EMPTY_TREE, &u, "--", path], MAX_DIFF_BYTES).map(cap);
        }
    }
    let base = base_of(repo, sha);
    let mut args = vec!["-M", &base, sha, "--"];
    if let Some(o) = orig {
        args.push(o);
    }
    args.push(path);
    git::run_looking_up_to(repo, "diff", &args, MAX_DIFF_BYTES).map(cap)
}

/// Diff of an uncommitted file against HEAD (staged + unstaged together).
pub fn worktree_file_diff(repo: &str, path: &str, orig: Option<&str>, untracked: bool) -> GitResult<String> {
    if untracked {
        // git reads the whole file into memory first
        let size = std::fs::symlink_metadata(PathBuf::from(repo).join(path)).map(|m| m.len()).unwrap_or(0);
        if size > MAX_NEW_FILE_BYTES {
            return Ok(format!("This new file is too large to show ({} MB).\n", size >> 20));
        }
        // --no-index exits 1 when the files differ, which is the normal case here.
        let out = git::run_looking_up_to(repo, "diff", &["--no-index", "--", "/dev/null", path], MAX_DIFF_BYTES);
        return Ok(cap(match out {
            Ok(s) => s,
            Err(GitError::Failed(msg)) => msg
                .split_once("failed: ")
                .map(|(_, d)| d.to_string())
                .unwrap_or(msg),
            Err(e) => return Err(e),
        }));
    }
    let has_head = git::succeeds(repo, &["rev-parse", "--verify", "--quiet", "HEAD"]);
    let base = if has_head { "HEAD" } else { EMPTY_TREE };
    if let Some(o) = orig {
        let both = git::run_looking_up_to(repo, "diff", &["-M", base, "--", o, path], MAX_DIFF_BYTES)?;
        // two files when the old name is in use again, or when too little is left of the old file
        if both.lines().filter(|l| l.starts_with("diff --git ")).count() == 1 {
            return Ok(cap(both));
        }
    }
    git::run_looking_up_to(repo, "diff", &[base, "--", path], MAX_DIFF_BYTES).map(cap)
}

// ---------------------------------------------------------------- operations

/// Fetch every remote, each with the account that belongs to its own host.
/// One that fails doesn't keep the others from being fetched.
pub fn fetch(repo: &str) -> GitResult<String> {
    let names = git::run(repo, &["remote"])?;
    let (mut done, mut failed) = (vec![], vec![]);
    for name in names.lines().filter(|n| !n.is_empty()) {
        let skip = |key: &str| git::run(repo, &["config", "--type=bool", "--get", &format!("remote.{name}.{key}")]).is_ok_and(|v| v.trim() == "true");
        if skip("skipFetchAll") || skip("skipDefaultUpdate") {
            continue;
        }
        match git::run_network(repo, name, &["fetch", "--prune", "--", name]) {
            Ok(out) => done.push(out),
            Err(e) => failed.push(format!("{name}: {e}")),
        }
    }
    if !failed.is_empty() {
        return Err(GitError::Failed(failed.join("\n")));
    }
    done.retain(|o| !o.is_empty());
    Ok(done.join("\n"))
}

/// The remote the checked-out branch pulls from, or pushes to.
pub fn branch_remote(repo: &str, push: bool) -> String {
    let b = current_branch(repo).unwrap_or_default();
    let mut keys = vec![format!("branch.{b}.remote")];
    if push {
        keys.splice(0..0, [format!("branch.{b}.pushRemote"), "remote.pushDefault".into()]);
    }
    keys.iter().find_map(|k| config_value(repo, k)).unwrap_or_else(|| "origin".into())
}

/// Pull. When both sides have new commits and the user never told git whether to
/// merge or rebase, git stops (and the page asks).
pub fn pull(repo: &str) -> GitResult<String> {
    let branch = current_branch(repo).unwrap_or_default();
    let set = git::run(repo, &["config", "--show-scope", "-z", "--get-regexp", r"^(pull\.(rebase|ff)|branch\..*\.rebase)$"]).unwrap_or_default();
    let how = if chose_how_to_pull(&set, &branch) { "--no-edit" } else { "--ff-only" };
    git::run_network(repo, &branch_remote(repo, false), &["pull", how])
}

/// From `git config --show-scope -z --get-regexp`: did the user decide? Git for
/// Windows ships pull.rebase=false in its system config, which is nobody's decision.
fn chose_how_to_pull(raw: &str, branch: &str) -> bool {
    let t: Vec<&str> = raw.split('\0').collect();
    t.chunks_exact(2).any(|c| {
        let key = c[1].split('\n').next().unwrap_or_default();
        c[0] != "system" && (key == "pull.rebase" || key == "pull.ff" || key == format!("branch.{branch}.rebase"))
    })
}

pub fn push(repo: &str) -> GitResult<String> {
    let has_upstream = git::succeeds(repo, &["rev-parse", "--abbrev-ref", "--symbolic-full-name", "@{u}"]);
    if has_upstream {
        git::run_network(repo, &branch_remote(repo, true), &["push"])
    } else {
        git::run_network(repo, "origin", &["push", "-u", "origin", "HEAD"])
    }
}

fn local_exists(repo: &str, name: &str) -> bool {
    git::succeeds(repo, &["show-ref", "--verify", "--quiet", &format!("refs/heads/{name}")])
}

pub fn current_branch(repo: &str) -> Option<String> {
    git::run(repo, &["symbolic-ref", "--quiet", "--short", "HEAD"])
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// `git switch`, quietly: otherwise it lists local changes afterwards, and goes
/// into a repo inside this one for that, whose filters would start.
pub fn switch(repo: &str, args: &[&str], to: &str) -> GitResult<String> {
    let mut all = vec!["switch", "--quiet"];
    all.extend_from_slice(args);
    let said = git::run_verbose(repo, &all)?;
    Ok(format!("{said}\nSwitched to {to}").trim().to_string())
}

/// Check out a branch. For "origin/x" switch to local "x", creating a
/// tracking branch when it does not exist yet.
pub fn checkout(repo: &str, name: &str, remote: bool) -> GitResult<String> {
    if remote {
        let local = name.split_once('/').map(|(_, b)| b).unwrap_or(name);
        if local_exists(repo, local) {
            switch(repo, &[local], local)
        } else {
            switch(repo, &["--track", name], local)
        }
    } else {
        switch(repo, &[name], name)
    }
}

pub fn checkout_commit(repo: &str, sha: &str) -> GitResult<String> {
    switch(repo, &["--detach", sha], &sha[..sha.len().min(7)])
}

pub fn create_branch(repo: &str, name: &str, at: &str, checkout: bool) -> GitResult<String> {
    if checkout {
        switch(repo, &["-c", name, at], name)
    } else {
        git::run_verbose(repo, &["branch", name, at])
    }
}

/// Apply one commit on top of the checked-out branch. A merge commit is
/// taken against its first parent. Conflicts leave a cherry-pick in progress
/// (the repo view offers Continue / Abort).
pub fn cherry_pick(repo: &str, sha: &str) -> GitResult<String> {
    let parents = git::run(repo, &["rev-list", "--parents", "-n", "1", sha])?;
    let merge = parents.split_whitespace().count() > 2;
    let mut args = vec!["-c", "core.editor=true", "cherry-pick"];
    if merge {
        args.extend(["-m", "1"]);
    }
    args.push(sha);
    git::run_verbose(repo, &args)
}

/// A lightweight tag, or an annotated one when there is a message.
pub fn create_tag(repo: &str, name: &str, sha: &str, message: &str) -> GitResult<String> {
    if message.trim().is_empty() {
        git::run_verbose(repo, &["tag", name, sha])
    } else {
        git::run_verbose(repo, &["tag", "-a", name, "-m", message, sha])
    }
}

/// The commit as a mail-style patch (git format-patch), written to `dest`.
pub fn save_patch(repo: &str, sha: &str, dest: &str) -> GitResult<()> {
    let patch = git::run(repo, &["format-patch", "-1", "--stdout", sha])?;
    std::fs::write(dest, patch).map_err(|e| GitError::Failed(format!("Saving {dest}: {e}")))
}

pub fn delete_branch(repo: &str, name: &str, force: bool) -> GitResult<String> {
    git::run_verbose(repo, &["branch", if force { "-D" } else { "-d" }, name])
}

fn require_head(repo: &str, branch: &str) -> GitResult<()> {
    if current_branch(repo).as_deref() == Some(branch) {
        Ok(())
    } else {
        Err(GitError::Failed(format!("Check out '{branch}' first.")))
    }
}

/// Move `branch` forward to `to` without a merge commit.
pub fn fast_forward(repo: &str, branch: &str, to: &str) -> GitResult<String> {
    if current_branch(repo).as_deref() == Some(branch) {
        git::run_verbose(repo, &["merge", "--ff-only", to])
    } else {
        // Updates a branch that is not checked out; refuses anything but a fast-forward.
        let spec = format!("{to}:refs/heads/{branch}");
        git::run_verbose(repo, &["fetch", ".", &spec]).map_err(|e| match e {
            GitError::Failed(m) if m.contains("non-fast-forward") => GitError::Failed(format!(
                "{branch} can't be fast-forwarded to {to}: both have commits the other lacks. Merge or rebase instead.\n{m}"
            )),
            e => e,
        })
    }
}

/// Merge `from` into `into`, which gets checked out for it and stays so. When git
/// refuses to start the merge, the branch from before is checked out again.
pub fn merge(repo: &str, into: &str, from: &str) -> GitResult<String> {
    let before = current_branch(repo);
    if before.as_deref() == Some(into) {
        return git::run_verbose(repo, &["merge", "--no-edit", from]);
    }
    if git::succeeds(repo, &["merge-base", "--is-ancestor", from, into]) {
        return Ok("Already up to date.".into());
    }
    let commit = git::run(repo, &["rev-parse", "HEAD"])?.trim().to_string();
    let switched = switch(repo, &["--no-guess", into], into).map_err(|e| match e {
        GitError::Failed(m) if m.contains("would be overwritten") => GitError::Failed(format!(
            "Commit or stash your changes first: checking out {into} would overwrite them.\n{m}"
        )),
        e => e,
    })?;
    match git::run_verbose(repo, &["merge", "--no-edit", from]) {
        Ok(said) => Ok(format!("{switched}\n{said}")),
        Err(e) => {
            // with conflicts there is a merge to go on with
            if !git::succeeds(repo, &["rev-parse", "--verify", "--quiet", "MERGE_HEAD"]) {
                let _ = match before {
                    Some(b) => switch(repo, &["--no-guess", &b], &b),
                    None => checkout_commit(repo, &commit),
                };
            }
            Err(e)
        }
    }
}

/// Rebase `branch` onto `onto`. git checks it out itself, after its own checks.
pub fn rebase(repo: &str, branch: &str, onto: &str) -> GitResult<String> {
    if !local_exists(repo, branch) {
        require_head(repo, branch)?; // git would take any commit here
    }
    git::run_verbose(repo, &["rebase", onto, branch])
}

/// Push local `branch` to `remote_ref` ("origin/staging").
pub fn push_to(repo: &str, branch: &str, remote_ref: &str) -> GitResult<String> {
    let (remote, target) = remote_ref
        .split_once('/')
        .ok_or_else(|| GitError::Failed(format!("'{remote_ref}' is not a remote branch")))?;
    let spec = format!("refs/heads/{branch}:refs/heads/{target}");
    git::run_network(repo, remote, &["push", remote, &spec])
}

/// Reset the checked-out `branch` to `to`. mode: soft | mixed | hard.
pub fn reset(repo: &str, branch: &str, to: &str, mode: &str) -> GitResult<String> {
    require_head(repo, branch)?;
    let flag = match mode {
        "soft" => "--soft",
        "hard" => "--hard",
        _ => "--mixed",
    };
    git::run_verbose(repo, &["reset", flag, to])
}

pub fn abort_operation(repo: &str, op: &str) -> GitResult<String> {
    match op {
        "merge" => git::run_verbose(repo, &["merge", "--abort"]),
        "rebase" => git::run_verbose(repo, &["rebase", "--abort"]),
        "cherry-pick" => git::run_verbose(repo, &["cherry-pick", "--abort"]),
        "revert" => git::run_verbose(repo, &["revert", "--abort"]),
        _ => Err(GitError::Failed(format!("unknown operation '{op}'"))),
    }
}

pub fn continue_operation(repo: &str, op: &str) -> GitResult<String> {
    let editor = ["-c", "core.editor=true"];
    let tail: &[&str] = match op {
        "merge" => &["commit", "--no-edit"],
        "rebase" => &["rebase", "--continue"],
        "cherry-pick" => &["cherry-pick", "--continue"],
        "revert" => &["revert", "--continue"],
        _ => return Err(GitError::Failed(format!("unknown operation '{op}'"))),
    };
    let args: Vec<&str> = editor.iter().chain(tail.iter()).copied().collect();
    let out = git::run_verbose(repo, &args);
    // resolved to what was already there: nothing is left to commit, and git
    // waits for someone to say "skip" (a rebase does that by itself)
    if out.is_err()
        && matches!(op, "cherry-pick" | "revert")
        && git::run(repo, &["diff", "--name-only", "--diff-filter=U"])?.trim().is_empty()
        && git::succeeds(repo, &["diff", "--cached", "--quiet", "HEAD"])
    {
        return git::run_verbose(repo, &["-c", "core.editor=true", op, "--skip"]);
    }
    out
}

// ---------------------------------------------------------------- identity

/// Who commits in this repo, and where that came from. The "profile" is
/// whichever includeIf file supplied user.email for this folder.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Identity {
    pub name: Option<String>,
    pub email: Option<String>,
    /// Config file that set user.email, with $HOME shortened to "~".
    pub source: Option<String>,
    /// Hosting service of the `origin` remote, e.g. "gitlab.com".
    pub push_host: Option<String>,
    /// Username pinned for that host by the profile (HTTPS pushes).
    pub push_account: Option<String>,
}

fn config_value(repo: &str, key: &str) -> Option<String> {
    git::run(repo, &["config", "--get", key])
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// Host of the `origin` remote ("github.com"), if it has a web form we understand.
fn origin_host(repo: &str) -> Option<String> {
    let url = git::run(repo, &["remote", "get-url", "origin"]).ok()?;
    let web = web_base(&url)?;
    let rest = web.split_once("://")?.1;
    Some(rest.split('/').next()?.to_lowercase())
}

pub fn identity(repo: &str) -> Identity {
    let push_host = origin_host(repo);
    let source = git::run(repo, &["config", "--show-origin", "--get", "user.email"])
        .ok()
        .and_then(|s| s.split('\t').next().map(str::to_string))
        .map(|origin| {
            let file = origin.trim_start_matches("file:").to_string();
            match std::env::var("HOME") {
                Ok(home) if file.starts_with(&home) => format!("~{}", &file[home.len()..]),
                _ => file,
            }
        });
    Identity {
        name: config_value(repo, "user.name"),
        email: config_value(repo, "user.email"),
        source,
        push_host: push_host.clone(),
        push_account: push_host.and_then(|h| config_value(repo, &crate::profiles::account_key(&h))),
    }
}

// ---------------------------------------------------------------- pull requests

/// Turn a remote URL into "https://host/owner/repo".
fn web_base(url: &str) -> Option<String> {
    let url = url.trim().trim_end_matches('/').trim_end_matches(".git");
    if let Some(rest) = url.strip_prefix("git@") {
        let (host, path) = rest.split_once(':')?;
        if host == "ssh.dev.azure.com" {
            let mut parts = path.trim_start_matches("v3/").splitn(3, '/');
            let (org, proj, repo) = (parts.next()?, parts.next()?, parts.next()?);
            return Some(format!("https://dev.azure.com/{org}/{proj}/_git/{repo}"));
        }
        return Some(format!("https://{host}/{path}"));
    }
    if let Some(rest) = url.strip_prefix("ssh://") {
        let rest = rest.split_once('@').map(|(_, r)| r).unwrap_or(rest);
        let (host, path) = rest.split_once('/')?;
        let host = host.split(':').next()?;
        return Some(format!("https://{host}/{path}"));
    }
    if url.starts_with("https://") || url.starts_with("http://") {
        // drop any user:token@ part so it never reaches the browser
        let (scheme, rest) = url.split_once("://")?;
        let rest = rest.split_once('@').map(|(_, r)| r).unwrap_or(rest);
        return Some(format!("{scheme}://{rest}"));
    }
    None
}

fn encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// The hosting service's "new pull/merge request" page for `head` into `base`.
/// GitHub-style compare pages also cover Gitea, Forgejo and GitHub Enterprise.
fn review_url(web: &str, base: &str, head: &str) -> String {
    let host = web
        .split_once("://")
        .map(|(_, r)| r.split('/').next().unwrap_or(""))
        .unwrap_or("")
        .to_lowercase();
    if host.contains("gitlab") {
        format!(
            "{web}/-/merge_requests/new?merge_request%5Bsource_branch%5D={}&merge_request%5Btarget_branch%5D={}",
            encode(head),
            encode(base)
        )
    } else if host.contains("bitbucket") {
        format!("{web}/pull-requests/new?source={}&dest={}", encode(head), encode(base))
    } else if host == "dev.azure.com" || host.ends_with(".visualstudio.com") {
        format!("{web}/pullrequestcreate?sourceRef={}&targetRef={}", encode(head), encode(base))
    } else {
        format!("{web}/compare/{base}...{head}?expand=1")
    }
}

/// URL that opens the "new pull/merge request" page on the remote's hosting service.
pub fn pull_request_url(repo: &str, base_ref: &str, head_ref: &str) -> GitResult<String> {
    let strip = |r: &str| r.split_once('/').map(|(_, b)| b.to_string()).unwrap_or_else(|| r.to_string());
    let remote = base_ref.split_once('/').map(|(r, _)| r).unwrap_or("origin");
    let url = git::run(repo, &["remote", "get-url", remote])?;
    let base = web_base(&url).ok_or_else(|| GitError::Failed(format!("cannot read remote URL '{}'", url.trim())))?;
    Ok(review_url(&base, &strip(base_ref), &strip(head_ref)))
}

// ---------------------------------------------------------------- open elsewhere

pub fn open_in(app: &str, path: &str) -> GitResult<()> {
    if crate::platform::open_in(app, path)? {
        Ok(())
    } else {
        Err(GitError::Failed(format!("could not open {path}")))
    }
}

pub fn display_name(path: &str) -> String {
    PathBuf::from(path)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn git_repo() -> (String, impl Fn(&[&str]) -> String) {
        let d = crate::profiles::testutil::home().join("r");
        std::fs::create_dir_all(&d).unwrap();
        let dir = d.clone();
        let g = move |a: &[&str]| {
            let o = std::process::Command::new("git").arg("-C").arg(&dir).args(a).output().unwrap();
            assert!(o.status.success(), "git {a:?}: {}", String::from_utf8_lossy(&o.stderr));
            String::from_utf8_lossy(&o.stdout).trim().to_string()
        };
        g(&["init", "-q", "-b", "main"]);
        g(&["config", "user.name", "T"]);
        g(&["config", "user.email", "t@x"]);
        g(&["config", "commit.gpgsign", "false"]);
        g(&["config", "tag.gpgsign", "false"]);
        // compare file contents byte for byte, whatever the machine's line-ending setting
        g(&["config", "core.autocrlf", "false"]);
        g(&["commit", "-q", "--allow-empty", "-m", "first"]);
        (d.to_string_lossy().to_string(), g)
    }

    #[test]
    fn an_uncommitted_rename_is_shown_as_one() {
        let (r, g) = git_repo();
        let d = PathBuf::from(&r);
        let old = "旧 name.txt";
        std::fs::write(d.join(old), "1\n2\n3\n4\n5\n").unwrap();
        g(&["add", "."]);
        g(&["commit", "-qm", "one"]);
        g(&["mv", old, "new.txt"]);
        let listed = crate::status::repo_status(&r).files;
        assert_eq!((listed[0].path.as_str(), listed[0].orig.as_deref()), ("new.txt", Some(old)));
        let diff = || worktree_file_diff(&r, "new.txt", Some(old), false).unwrap();
        let same = diff();
        assert!(same.contains(&format!("rename from {old}\n")) && !same.contains("@@"), "{same}");
        // changed as well: only what changed
        std::fs::write(d.join("new.txt"), "1\n2\n3\n4\nfive\n").unwrap();
        let edited = diff();
        assert!(edited.contains("rename from") && edited.contains("-5\n+five") && !edited.contains("+1\n"), "{edited}");
        // a new file under the old name is not part of it
        std::fs::write(d.join(old), "another\n").unwrap();
        assert_eq!(diff(), edited);
        g(&["add", "."]);
        assert!(!diff().contains("another"));
        std::fs::remove_file(d.join(old)).unwrap();
        g(&["add", "-A"]);
        // so different by now that git sees a new file: that file alone
        std::fs::write(d.join("new.txt"), "a\nb\nc\nd\ne\nf\ng\n").unwrap();
        let other = diff();
        assert!(other.contains("+a\n") && !other.contains(old), "{other}");
    }

    #[test]
    fn only_the_users_own_settings_decide_how_to_pull() {
        assert!(!chose_how_to_pull("", "main"));
        assert!(!chose_how_to_pull("system\0pull.rebase\nfalse\0", "main"), "as Git for Windows comes");
        assert!(chose_how_to_pull("system\0pull.rebase\nfalse\0global\0pull.rebase\nfalse\0", "main"));
        assert!(chose_how_to_pull("local\0pull.ff\nonly\0", "main"));
        assert!(chose_how_to_pull("local\0branch.main.rebase\ntrue\0", "main"));
        assert!(!chose_how_to_pull("local\0branch.other.rebase\ntrue\0", "main"));
    }

    #[test]
    fn fetch_gets_every_remote_even_when_one_is_broken() {
        let (r, g) = git_repo();
        g(&["commit", "-q", "--allow-empty", "-m", "one"]);
        let base = crate::profiles::testutil::home();
        for n in ["a", "c"] {
            let d = base.join(format!("{n}.git"));
            g(&["clone", "-q", "--bare", ".", &d.to_string_lossy()]);
            g(&["remote", "add", n, &d.to_string_lossy()]);
        }
        g(&["remote", "add", "b", &base.join("missing.git").to_string_lossy()]);
        let e = fetch(&r).unwrap_err().to_string();
        assert!(e.contains("b: ") && !e.contains("a: "), "{e}");
        g(&["rev-parse", "--verify", "refs/remotes/a/main"]);
        g(&["rev-parse", "--verify", "refs/remotes/c/main"]);
        g(&["config", "remote.b.skipFetchAll", "true"]);
        fetch(&r).unwrap();
        g(&["config", "branch.main.remote", "a"]);
        assert_eq!((branch_remote(&r, false), branch_remote(&r, true)), ("a".to_string(), "a".to_string()));
        g(&["config", "remote.pushDefault", "c"]);
        assert_eq!((branch_remote(&r, false), branch_remote(&r, true)), ("a".to_string(), "c".to_string()));
    }

    /// main and feature, each with its own commit; feature is checked out.
    fn two_branches(conflict: bool) -> (String, impl Fn(&[&str]) -> String, impl Fn(&str, &str)) {
        let (r, g) = git_repo();
        let dir = std::path::PathBuf::from(&r);
        let w = move |f: &str, t: &str| std::fs::write(dir.join(f), t).unwrap();
        w("shared.txt", "start\n");
        g(&["add", "."]);
        g(&["commit", "-q", "-m", "shared"]);
        g(&["switch", "-q", "-c", "feature"]);
        w(if conflict { "shared.txt" } else { "f.txt" }, "feature\n");
        g(&["add", "."]);
        g(&["commit", "-q", "-m", "feature work"]);
        g(&["switch", "-q", "main"]);
        w(if conflict { "shared.txt" } else { "m.txt" }, "main\n");
        g(&["add", "."]);
        g(&["commit", "-q", "-m", "main work"]);
        g(&["switch", "-q", "feature"]);
        (r, g, w)
    }

    #[test]
    fn merging_into_another_branch_checks_it_out() {
        let (r, g, _) = two_branches(false);
        let feature = g(&["rev-parse", "feature"]);
        merge(&r, "main", "feature").unwrap();
        assert_eq!(current_branch(&r).as_deref(), Some("main"));
        assert_eq!(g(&["rev-parse", "main^2"]), feature);
        assert_eq!(g(&["rev-parse", "feature"]), feature, "the dragged branch stays as it was");
        // nothing left to merge: stays where it is
        g(&["switch", "-q", "feature"]);
        assert!(merge(&r, "main", "feature").unwrap().contains("up to date"));
        assert_eq!(current_branch(&r).as_deref(), Some("feature"));
        assert!(merge(&r, "missing", "feature").is_err());
    }

    #[test]
    fn a_merge_into_another_branch_with_conflicts_can_be_aborted() {
        let (r, g, _) = two_branches(true);
        let main = g(&["rev-parse", "main"]);
        assert!(merge(&r, "main", "feature").is_err());
        assert_eq!(current_branch(&r).as_deref(), Some("main"));
        g(&["rev-parse", "--verify", "MERGE_HEAD"]);
        abort_operation(&r, "merge").unwrap();
        assert_eq!(g(&["rev-parse", "main"]), main);
    }

    #[test]
    fn a_merge_that_cannot_start_leaves_everything_as_it_was() {
        // an untracked file where feature brings one: the switch works, the merge is refused
        let (r, g, w) = two_branches(false);
        g(&["switch", "-q", "-c", "third", "main"]);
        w("f.txt", "mine\n");
        let main = g(&["rev-parse", "main"]);
        assert!(merge(&r, "main", "feature").is_err());
        assert_eq!(current_branch(&r).as_deref(), Some("third"));
        assert_eq!(g(&["rev-parse", "main"]), main);
        assert_eq!(std::fs::read_to_string(std::path::Path::new(&r).join("f.txt")).unwrap(), "mine\n");
        // a changed file in the way of the switch itself
        std::fs::remove_file(std::path::Path::new(&r).join("f.txt")).unwrap();
        g(&["switch", "-q", "feature"]);
        w("f.txt", "changed\n");
        let e = merge(&r, "main", "feature").unwrap_err().to_string();
        assert!(e.starts_with("Commit or stash your changes first: checking out main"), "{e}");
        assert_eq!(current_branch(&r).as_deref(), Some("feature"));
        assert_eq!(std::fs::read_to_string(std::path::Path::new(&r).join("f.txt")).unwrap(), "changed\n");
    }

    #[test]
    fn rebasing_another_branch_checks_it_out() {
        let (r, g, w) = two_branches(false);
        g(&["switch", "-q", "main"]);
        rebase(&r, "feature", "main").unwrap();
        assert_eq!(current_branch(&r).as_deref(), Some("feature"));
        assert_eq!(g(&["rev-parse", "feature^"]), g(&["rev-parse", "main"]));
        g(&["switch", "-q", "main"]);
        w("m.txt", "changed\n");
        assert!(rebase(&r, "feature", "main").is_err(), "changes are not lost");
        assert_eq!(current_branch(&r).as_deref(), Some("main"));
    }

    #[test]
    fn another_branch_is_fast_forwarded_where_it_is() {
        let (r, g, _) = two_branches(false);
        g(&["switch", "-q", "-c", "next", "main"]);
        g(&["commit", "-q", "--allow-empty", "-m", "ahead"]);
        fast_forward(&r, "main", "next").unwrap();
        assert_eq!(g(&["rev-parse", "main"]), g(&["rev-parse", "next"]));
        assert_eq!(current_branch(&r).as_deref(), Some("next"));
        let e = fast_forward(&r, "main", "feature").unwrap_err().to_string();
        assert!(e.starts_with("main can't be fast-forwarded to feature:"), "{e}");
    }

    #[test]
    fn cherry_pick_copies_a_commit_from_another_branch() {
        let (r, g) = git_repo();
        g(&["switch", "-q", "-c", "feature"]);
        std::fs::write(std::path::Path::new(&r).join("a.txt"), "fix\n").unwrap();
        g(&["add", "a.txt"]);
        g(&["commit", "-q", "-m", "the fix"]);
        let fix = g(&["rev-parse", "HEAD"]);
        g(&["switch", "-q", "main"]);
        g(&["commit", "-q", "--allow-empty", "-m", "main moved on"]);
        cherry_pick(&r, &fix).unwrap();
        assert_eq!(g(&["log", "-1", "--format=%s"]), "the fix");
        assert_ne!(g(&["rev-parse", "HEAD"]), fix, "a copy, not the same commit");
        assert!(std::path::Path::new(&r).join("a.txt").exists());
    }

    #[test]
    fn cherry_pick_of_a_merge_takes_the_first_parent() {
        let (r, g) = git_repo();
        g(&["switch", "-q", "-c", "side"]);
        std::fs::write(std::path::Path::new(&r).join("s.txt"), "side\n").unwrap();
        g(&["add", "s.txt"]);
        g(&["commit", "-q", "-m", "side work"]);
        g(&["switch", "-q", "main"]);
        g(&["switch", "-q", "-c", "target"]);
        g(&["switch", "-q", "main"]);
        g(&["merge", "-q", "--no-ff", "-m", "merge side", "side"]);
        let m = g(&["rev-parse", "HEAD"]);
        g(&["switch", "-q", "target"]);
        cherry_pick(&r, &m).unwrap();
        assert!(std::path::Path::new(&r).join("s.txt").exists());
    }

    #[test]
    fn a_stash_shows_its_changes_and_its_new_files() {
        let (r, g) = git_repo();
        let p = |f: &str| std::path::Path::new(&r).join(f);
        std::fs::write(p("kept.txt"), "one\n").unwrap();
        g(&["add", "kept.txt"]);
        g(&["commit", "-q", "-m", "add kept"]);
        std::fs::write(p("kept.txt"), "two\n").unwrap();
        std::fs::write(p("new.txt"), "fresh\n").unwrap();
        crate::stash::push(&r, "my work", true).unwrap();
        let s = &crate::stash::list(&r).unwrap()[0];
        assert_eq!(s.message, "my work");
        let d = commit_detail(&r, &s.sha).unwrap();
        let mut names: Vec<_> = d.files.iter().map(|f| format!("{} {}", f.status, f.path)).collect();
        names.sort();
        assert_eq!(names, vec!["A new.txt", "M kept.txt"]);
        assert!(commit_file_diff(&r, &s.sha, "new.txt", None).unwrap().contains("+fresh"));
        assert!(commit_file_diff(&r, &s.sha, "kept.txt", None).unwrap().contains("+two"));
        // and pop brings both back
        crate::stash::pop(&r, &s.sha).unwrap();
        assert_eq!(std::fs::read_to_string(p("kept.txt")).unwrap(), "two\n");
        assert_eq!(std::fs::read_to_string(p("new.txt")).unwrap(), "fresh\n");
        assert!(crate::stash::list(&r).unwrap().is_empty(), "pop removes the stash");
    }

    #[test]
    fn tags_light_and_annotated() {
        let (r, g) = git_repo();
        let head = g(&["rev-parse", "HEAD"]);
        create_tag(&r, "v1", &head, "").unwrap();
        create_tag(&r, "v2", &head, "Release two").unwrap();
        assert_eq!(g(&["cat-file", "-t", "v1"]), "commit");
        assert_eq!(g(&["cat-file", "-t", "v2"]), "tag");
        assert_eq!(g(&["tag", "-l", "--format=%(contents:subject)", "v2"]), "Release two");
        let dest = std::path::Path::new(&r).join("x.patch");
        save_patch(&r, &head, dest.to_str().unwrap()).unwrap();
        assert!(std::fs::read_to_string(&dest).unwrap().contains("Subject: [PATCH] first"));
    }

    #[test]
    fn review_url_per_host() {
        let gh = review_url("https://github.com/Org/app", "main", "feature/x");
        assert_eq!(gh, "https://github.com/Org/app/compare/main...feature/x?expand=1");

        let gl = review_url("https://gitlab.com/group/sub/app", "main", "fix");
        assert_eq!(
            gl,
            "https://gitlab.com/group/sub/app/-/merge_requests/new?merge_request%5Bsource_branch%5D=fix&merge_request%5Btarget_branch%5D=main"
        );

        let self_gl = review_url("https://gitlab.company.dev/team/app", "develop", "f");
        assert!(self_gl.starts_with("https://gitlab.company.dev/team/app/-/merge_requests/new?"), "{self_gl}");

        let bb = review_url("https://bitbucket.org/team/app", "main", "fix");
        assert_eq!(bb, "https://bitbucket.org/team/app/pull-requests/new?source=fix&dest=main");

        let az = review_url("https://dev.azure.com/org/proj/_git/app", "main", "fix");
        assert_eq!(
            az,
            "https://dev.azure.com/org/proj/_git/app/pullrequestcreate?sourceRef=fix&targetRef=main"
        );

        // anything else (Gitea, Forgejo, self-hosted GitHub) uses the GitHub-style compare page
        let gitea = review_url("https://gitea.example.com/team/app", "main", "fix");
        assert_eq!(gitea, "https://gitea.example.com/team/app/compare/main...fix?expand=1");
    }

    #[test]
    fn review_url_escapes_branch_names() {
        let gl = review_url("https://gitlab.com/g/app", "main", "feat/a b#1");
        assert!(gl.contains("source_branch%5D=feat%2Fa%20b%231"), "{gl}");
    }

    #[test]
    fn azure_ssh_remote_maps_to_web_url() {
        assert_eq!(
            web_base("git@ssh.dev.azure.com:v3/org/proj/app").as_deref(),
            Some("https://dev.azure.com/org/proj/_git/app")
        );
    }

    #[test]
    fn web_base_handles_common_remote_forms() {
        assert_eq!(web_base("git@github.com:Org/repo.git").as_deref(), Some("https://github.com/Org/repo"));
        assert_eq!(web_base("https://github.com/Org/repo.git").as_deref(), Some("https://github.com/Org/repo"));
        assert_eq!(
            web_base("https://user:ghp_secret@github.com/Org/repo.git").as_deref(),
            Some("https://github.com/Org/repo"),
            "credentials in the URL must be dropped"
        );
        assert_eq!(web_base("ssh://git@gitea:2222/Mosaic/api.git").as_deref(), Some("https://gitea/Mosaic/api"));
    }

    #[test]
    fn parses_branches_and_skips_remote_head() {
        let out = "refs/heads/development\u{1f}aaa\u{1f}origin/development\u{1f}*\u{1f}[ahead 1]\n\
                   refs/remotes/origin/HEAD\u{1f}bbb\u{1f}\u{1f} \u{1f}\n\
                   refs/remotes/origin/staging\u{1f}ccc\u{1f}\u{1f} \u{1f}\n";
        let b = parse_branches(out);
        assert_eq!(b.len(), 2);
        assert!(b[0].is_head && !b[0].remote);
        assert_eq!(b[0].upstream.as_deref(), Some("origin/development"));
        assert_eq!(b[1].name, "origin/staging");
        assert!(b[1].remote);
    }

    #[test]
    fn parses_name_status_with_renames() {
        let raw = "M\0a.txt\0R100\0old.txt\0new.txt\0D\0gone.txt\0";
        let f = parse_name_status(raw);
        assert_eq!(f.len(), 3);
        assert_eq!(f[1].status, "R");
        assert_eq!(f[1].orig.as_deref(), Some("old.txt"));
        assert_eq!(f[1].path, "new.txt");
        assert_eq!(f[2].status, "D");
    }
}
