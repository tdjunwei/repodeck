pub mod config;
mod i18n;
pub mod platform;
pub mod git;
pub mod graph;
mod repo;
pub mod file_history;
pub mod status;
mod sync;
pub mod profiles;
pub mod manage;
pub mod accounts;
pub mod pulls;
pub mod tags;
mod trust;
#[cfg(test)]
mod hostile_tests;
pub mod jira;
pub mod watch;
pub mod agents;
pub mod commit;
pub mod ai;
pub mod stash;
pub mod ssh;

use std::sync::Mutex;
use tauri::{AppHandle, Manager, State};

use config::Settings;
use git::{GitError, GitResult};

/// Entry points for the real-repo smoke test in `tests/`.
#[doc(hidden)]
pub mod smoke {
    pub fn scan(root: &str, depth: usize) -> Vec<String> {
        crate::repo::scan(root, depth)
    }
    pub fn statuses(paths: &[String]) -> Vec<crate::status::RepoStatus> {
        paths.iter().map(|p| crate::status::repo_status(p)).collect()
    }
    pub fn gh() -> crate::git::GitResult<crate::manage::GhRepos> {
        crate::manage::github_repos()
    }
    pub fn profiles() -> crate::git::GitResult<Vec<crate::profiles::Profile>> {
        let home = crate::home_dir();
        crate::profiles::list(&crate::profiles::global_config_path(&home), &home)
    }
    pub fn graph(path: &str, limit: usize) -> crate::git::GitResult<crate::graph::Graph> {
        crate::graph::load(path, limit)
    }
}

/// git credential helper mode (see accounts::helper).
pub fn credential_helper(args: &[String]) {
    accounts::helper::run(args, &accounts::providers::OauthRefresher);
}

struct AppState {
    settings: Mutex<Settings>,
}

fn config_dir(app: &AppHandle) -> std::path::PathBuf {
    // a separate setup for trying things out; accounts and trust follow it too
    if let Some(d) = std::env::var_os("REPODECK_CONFIG_DIR") {
        return d.into();
    }
    app.path()
        .app_config_dir()
        .unwrap_or_else(|_| std::env::temp_dir().join("repo-deck"))
}

/// Run blocking git work off the main thread.
async fn blocking<T, F>(f: F) -> GitResult<T>
where
    T: Send + 'static,
    F: FnOnce() -> GitResult<T> + Send + 'static,
{
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| GitError::Failed(format!("background task failed: {e}")))?
}

// ---------------------------------------------------------------- settings

#[tauri::command]
fn get_settings(state: State<'_, AppState>) -> Settings {
    state.settings.lock().unwrap().clone()
}

#[tauri::command]
fn save_settings(app: AppHandle, state: State<'_, AppState>, settings: Settings) -> GitResult<Settings> {
    let settings = settings.normalize();
    let mut now = state.settings.lock().unwrap(); // one save at a time
    config::save(config_dir(&app), &settings)?;
    *now = settings.clone();
    Ok(settings)
}

// ---------------------------------------------------------------- overview

#[tauri::command]
async fn scan_repos(roots: Vec<String>, depth: usize) -> GitResult<Vec<String>> {
    blocking(move || {
        let mut all: Vec<String> = roots.iter().flat_map(|r| repo::scan(r, depth)).collect();
        all.sort();
        all.dedup();
        Ok(all)
    })
    .await
}

/// Status of many repos at once, 8 at a time.
#[tauri::command]
async fn repo_statuses(paths: Vec<String>) -> GitResult<Vec<status::RepoStatus>> {
    blocking(move || {
        let next = std::sync::atomic::AtomicUsize::new(0);
        let results = Mutex::new(Vec::with_capacity(paths.len()));
        std::thread::scope(|s| {
            for _ in 0..8 {
                s.spawn(|| loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(p) = paths.get(i) else { break };
                    let st = status::repo_status(p);
                    results.lock().unwrap().push((i, st));
                });
            }
        });
        let mut r = results.into_inner().unwrap();
        r.sort_by_key(|(i, _)| *i);
        Ok(r.into_iter().map(|(_, s)| s).collect())
    })
    .await
}

#[tauri::command]
async fn repo_status(path: String) -> GitResult<status::RepoStatus> {
    blocking(move || Ok(status::repo_status(&path))).await
}

// ---------------------------------------------------------------- one repo

#[tauri::command]
async fn load_graph(path: String, limit: usize) -> GitResult<graph::Graph> {
    blocking(move || graph::load(&path, limit)).await
}

#[tauri::command]
async fn list_branches(path: String) -> GitResult<Vec<repo::Branch>> {
    blocking(move || repo::branches(&path)).await
}

#[tauri::command]
async fn commit_detail(path: String, sha: String) -> GitResult<repo::CommitDetail> {
    blocking(move || repo::commit_detail(&path, &sha)).await
}

#[tauri::command]
async fn commit_file_diff(path: String, sha: String, file: String, orig: Option<String>) -> GitResult<String> {
    blocking(move || repo::commit_file_diff(&path, &sha, &file, orig.as_deref())).await
}

#[tauri::command]
async fn file_history(path: String, rev: String, file: String, limit: usize) -> GitResult<file_history::FileHistory> {
    blocking(move || file_history::history(&path, &rev, &file, limit)).await
}

#[tauri::command]
async fn file_blame(path: String, rev: String, file: String) -> GitResult<file_history::Blame> {
    blocking(move || file_history::blame(&path, &rev, &file).map_err(|e| file_history::plain(e, &file))).await
}

#[tauri::command]
async fn worktree_file_diff(path: String, file: String, orig: Option<String>, untracked: bool) -> GitResult<String> {
    blocking(move || repo::worktree_file_diff(&path, &file, orig.as_deref(), untracked)).await
}

// ---------------------------------------------------------------- operations

// ---------------------------------------------------------------- trust

/// The programs and hooks a repo brings along, for the question to the user.
#[tauri::command]
async fn trust_findings(path: String) -> GitResult<trust::Findings> {
    blocking(move || trust::findings(&path)).await
}

#[tauri::command]
async fn trust_list() -> GitResult<trust::Trusted> {
    blocking(|| Ok(trust::list())).await
}

/// folder: everything in `path`, not only a repo there.
#[tauri::command]
async fn trust_add(path: String, folder: bool) -> GitResult<trust::Trusted> {
    blocking(move || trust::add(&path, folder)).await
}

#[tauri::command]
async fn trust_remove(path: String) -> GitResult<trust::Trusted> {
    blocking(move || trust::remove(&path)).await
}

/// How the checked-out branch and its remote copy differ, freshly fetched.
#[tauri::command]
async fn divergence(path: String, push: bool) -> GitResult<sync::Divergence> {
    blocking(move || {
        trust::fetch(&path)?;
        sync::divergence(&path, push)
    })
    .await
}

/// One entry point for every write operation, so the UI handles them uniformly.
#[tauri::command]
async fn git_action(path: String, action: String, args: Vec<String>) -> GitResult<String> {
    blocking(move || {
        let a = |i: usize| -> GitResult<&str> {
            args.get(i)
                .map(String::as_str)
                .ok_or_else(|| GitError::Failed(format!("{action}: missing argument {i}")))
        };
        // every argument is a name or a mode, except a tag's message
        for (i, name) in args.iter().enumerate() {
            if !(action == "createTag" && i == 2) {
                git::check_name(name)?;
            }
        }
        match action.as_str() {
            "fetch" => trust::fetch(&path)?,
            "push" | "pushTo" | "forcePush" => trust::push(&path)?,
            _ => trust::act(&path)?,
        }
        platform::wait_for_shell_path(); // for hooks
        match action.as_str() {
            "fetch" => repo::fetch(&path),
            "pull" => repo::pull(&path),
            "push" => repo::push(&path),
            "pullWith" => sync::pull_with(&path, a(0)?, a(1)? == "remember"),
            "forcePush" => sync::force_push(&path, a(0)?, a(1)?, a(2)?, a(3)?),
            "checkout" => repo::checkout(&path, a(0)?, a(1)? == "remote"),
            "checkoutCommit" => repo::checkout_commit(&path, a(0)?),
            "cherryPick" => repo::cherry_pick(&path, a(0)?),
            "createTag" => repo::create_tag(&path, a(0)?, a(1)?, args.get(2).map(String::as_str).unwrap_or("")),
            "createBranch" => repo::create_branch(&path, a(0)?, a(1)?, a(2)? == "checkout"),
            "deleteBranch" => repo::delete_branch(&path, a(0)?, a(1)? == "force"),
            "fastForward" => repo::fast_forward(&path, a(0)?, a(1)?),
            "merge" => repo::merge(&path, a(0)?, a(1)?),
            "rebase" => repo::rebase(&path, a(0)?, a(1)?),
            "pushTo" => repo::push_to(&path, a(0)?, a(1)?),
            "reset" => repo::reset(&path, a(0)?, a(1)?, a(2)?),
            "abort" => repo::abort_operation(&path, a(0)?),
            "continue" => repo::continue_operation(&path, a(0)?),
            other => Err(GitError::Failed(format!("unknown action '{other}'"))),
        }
    })
    .await
}

fn home_dir() -> std::path::PathBuf {
    platform::home_dir()
}

#[tauri::command]
async fn clone_repo(url: String, parent: String, name: String, account: Option<String>) -> GitResult<String> {
    blocking(move || manage::clone(&url, &parent, &name, account.as_deref())).await
}

#[tauri::command]
fn suggest_repo_name(url: String) -> Option<String> {
    manage::repo_name_from_url(&url)
}

#[tauri::command]
async fn init_repo(path: String) -> GitResult<String> {
    blocking(move || manage::init(&path)).await
}

#[tauri::command]
async fn find_repo_root(path: String) -> GitResult<Option<String>> {
    blocking(move || Ok(manage::repo_root(&path))).await
}

#[tauri::command]
async fn github_repos() -> GitResult<manage::GhRepos> {
    blocking(manage::github_repos).await
}

// ---------------------------------------------------------------- accounts

use accounts::service as acct;
use accounts::{Connection, Provider};

#[tauri::command]
fn list_connections() -> Vec<Connection> {
    acct::list()
}

#[tauri::command]
async fn cli_accounts(provider: Provider) -> GitResult<Vec<String>> {
    blocking(move || Ok(acct::cli_accounts(provider))).await
}

#[tauri::command]
async fn gh_switch(username: String) -> GitResult<()> {
    blocking(move || acct::gh_switch(&username)).await
}

#[tauri::command]
async fn device_start(provider: Provider, host: String, client_id: Option<String>) -> GitResult<acct::DeviceStartView> {
    blocking(move || acct::device_start(provider, &host, client_id.as_deref())).await
}

#[tauri::command]
async fn device_poll(provider: Provider, host: String, client_id: String, device_code: String, custom: bool, profile: String) -> GitResult<acct::PollView> {
    blocking(move || acct::device_poll(provider, &host, &client_id, &device_code, custom, &profile)).await
}

#[tauri::command]
async fn connect_token(provider: Provider, host: String, token: String, login: Option<String>, orgs: Vec<String>, profile: String) -> GitResult<Connection> {
    blocking(move || acct::connect_token(provider, &host, &token, login.as_deref(), orgs, &profile)).await
}

#[tauri::command]
async fn connect_cli(provider: Provider, profile: String, username: String) -> GitResult<Connection> {
    blocking(move || acct::connect_cli(provider, &profile, &username)).await
}

#[tauri::command]
async fn disconnect(id: String) -> GitResult<()> {
    blocking(move || acct::disconnect(&id)).await
}

// ---------------------------------------------------------------- pull requests

#[tauri::command]
async fn jira_my_issues(path: String) -> GitResult<jira::MyIssues> {
    blocking(move || jira::my_issues(&path)).await
}

#[tauri::command]
async fn jira_issue(path: String, key: String) -> GitResult<jira::Issue> {
    blocking(move || jira::issue(&path, &key)).await
}

/// Agent sessions in the repo's worktrees.
#[tauri::command]
async fn agent_sessions(roots: Vec<String>) -> GitResult<Vec<agents::Session>> {
    blocking(move || Ok(agents::sessions(&roots))).await
}

/// Which agent CLIs are installed.
#[tauri::command]
async fn agent_tools() -> GitResult<Vec<String>> {
    blocking(|| Ok(["claude", "codex"].iter().filter(|n| ai::find_cli(n).is_some()).map(|n| n.to_string()).collect())).await
}

#[tauri::command]
async fn agent_start(dir: String, tool: agents::Tool, resume: Option<String>) -> GitResult<()> {
    blocking(move || {
        trust::act(&dir)?;
        agents::start(&dir, tool, resume.as_deref())
    }).await
}

/// Watch the open repo; changes arrive as "repo-changed" events.
#[tauri::command]
fn watch_repo(app: tauri::AppHandle, state: State<'_, watch::RepoWatch>, path: String) -> GitResult<()> {
    use tauri::Emitter;
    watch::start(&state, &path, move |c| {
        let _ = app.emit("repo-changed", c);
    })
}

#[tauri::command]
async fn commit_url(path: String, sha: String) -> GitResult<String> {
    blocking(move || pulls::commit_url(&path, &sha)).await
}

#[tauri::command]
async fn save_patch(path: String, sha: String, dest: String) -> GitResult<()> {
    blocking(move || repo::save_patch(&path, &sha, &dest)).await
}

#[tauri::command]
async fn pr_site(path: String) -> GitResult<pulls::Site> {
    blocking(move || Ok(pulls::site(&path))).await
}

#[tauri::command]
async fn pr_list(path: String) -> GitResult<Vec<pulls::PullSummary>> {
    blocking(move || pulls::list(&path)).await
}

#[tauri::command]
async fn pr_detail(path: String, number: u64) -> GitResult<pulls::PullDetail> {
    blocking(move || pulls::detail(&path, number)).await
}

#[tauri::command]
async fn pr_create(path: String, base: String, head: String, title: String, body: String, draft: bool) -> GitResult<pulls::PullSummary> {
    blocking(move || {
        trust::push(&path)?; // the branch may have to go there first
        pulls::create(&path, &base, &head, &title, &body, draft)
    }).await
}

#[tauri::command]
async fn pr_merge(path: String, number: u64, method: String, head: String) -> GitResult<()> {
    blocking(move || pulls::merge(&path, number, &method, &head)).await
}

#[tauri::command]
async fn pr_close(path: String, number: u64) -> GitResult<()> {
    blocking(move || pulls::close(&path, number)).await
}

#[tauri::command]
async fn pr_comment(path: String, number: u64, body: String) -> GitResult<()> {
    blocking(move || pulls::comment(&path, number, &body)).await
}

#[tauri::command]
async fn pr_checkout(path: String, number: u64, head: String, same_repo: bool) -> GitResult<String> {
    blocking(move || {
        trust::act(&path)?;
        platform::wait_for_shell_path();
        pulls::checkout(&path, number, &head, same_repo)
    }).await
}

// ---------------------------------------------------------------- AI

fn settings_now(state: &State<'_, AppState>) -> Settings {
    state.settings.lock().unwrap().clone()
}

#[tauri::command]
async fn ai_status(state: State<'_, AppState>) -> GitResult<ai::AiStatus> {
    let s = settings_now(&state);
    blocking(move || Ok(ai::status(&s))).await
}

#[tauri::command]
async fn ai_set_key(provider: String, key: Option<String>) -> GitResult<()> {
    blocking(move || ai::set_key(&provider, key.as_deref())).await
}

#[tauri::command]
async fn ai_test(state: State<'_, AppState>) -> GitResult<String> {
    let s = settings_now(&state);
    blocking(move || ai::test(&s)).await
}

#[tauri::command]
async fn ai_commit_message(state: State<'_, AppState>, path: String) -> GitResult<ai::Drafted> {
    let s = settings_now(&state);
    blocking(move || ai::commit_message(&s, &path)).await
}

#[tauri::command]
async fn ai_pr_text(state: State<'_, AppState>, path: String, base: String, head: String) -> GitResult<ai::Drafted> {
    let s = settings_now(&state);
    blocking(move || ai::pr_text(&s, &path, &base, &head)).await
}

#[tauri::command]
async fn ai_review_staged(state: State<'_, AppState>, path: String) -> GitResult<ai::Review> {
    let s = settings_now(&state);
    blocking(move || ai::review_staged(&s, &path)).await
}

#[tauri::command]
async fn ai_review_pull(state: State<'_, AppState>, path: String, number: u64) -> GitResult<ai::Review> {
    let s = settings_now(&state);
    blocking(move || ai::review_pull(&s, &path, number)).await
}

#[tauri::command]
async fn account_profile(path: String) -> GitResult<Option<String>> {
    blocking(move || Ok(status::account_profile(&path))).await
}

#[tauri::command]
async fn ssh_info(id: String) -> GitResult<acct::SshInfo> {
    blocking(move || acct::ssh_info(&id)).await
}

#[tauri::command]
async fn ssh_use(id: String, existing: Option<String>, title: String, terminal: bool) -> GitResult<acct::SshInfo> {
    blocking(move || acct::ssh_use(&id, existing.as_deref(), &title, terminal)).await
}

#[tauri::command]
async fn ssh_remove(id: String) -> GitResult<()> {
    blocking(move || acct::ssh_remove(&id)).await
}

#[tauri::command]
async fn ssh_add_to_account(id: String, title: String) -> GitResult<acct::AddKey> {
    blocking(move || acct::ssh_add_to_account(&id, &title)).await
}

#[tauri::command]
async fn stash_list(path: String) -> GitResult<Vec<stash::Stash>> {
    blocking(move || stash::list(&path)).await
}

#[tauri::command]
async fn stash_push(path: String, message: String, untracked: bool) -> GitResult<String> {
    blocking(move || {
        trust::act(&path)?;
        platform::wait_for_shell_path();
        stash::push(&path, &message, untracked)
    }).await
}

#[tauri::command]
async fn stash_apply(path: String, sha: String, pop: bool) -> GitResult<String> {
    blocking(move || {
        trust::act(&path)?;
        platform::wait_for_shell_path();
        if pop { stash::pop(&path, &sha) } else { stash::apply(&path, &sha) }
    }).await
}

#[tauri::command]
async fn stash_drop(path: String, sha: String) -> GitResult<String> {
    blocking(move || {
        trust::act(&path)?;
        stash::drop_stash(&path, &sha)
    }).await
}

#[tauri::command]
async fn worktree_list(path: String) -> GitResult<Vec<stash::Worktree>> {
    blocking(move || stash::worktrees(&path)).await
}

#[tauri::command]
async fn worktree_add(path: String, dir: String, branch: String, new_branch: bool, base: String) -> GitResult<String> {
    blocking(move || {
        trust::act(&path)?;
        platform::wait_for_shell_path();
        stash::add_worktree(&path, &dir, &branch, new_branch, &base)
    }).await
}

#[tauri::command]
async fn worktree_remove(path: String, dir: String, force: bool) -> GitResult<String> {
    blocking(move || {
        trust::act(&path)?;
        stash::remove_worktree(&path, &dir, force)
    }).await
}

#[tauri::command]
async fn discard_changes(path: String, tracked: Vec<String>, untracked: Vec<String>) -> GitResult<()> {
    blocking(move || {
        trust::act(&path)?;
        commit::discard(&path, &tracked, &untracked)
    }).await
}

#[tauri::command]
async fn revert_commit(path: String, sha: String) -> GitResult<String> {
    blocking(move || {
        trust::act(&path)?;
        platform::wait_for_shell_path();
        commit::revert(&path, &sha)
    }).await
}

#[tauri::command]
async fn reword_commit(path: String, sha: String, message: String) -> GitResult<String> {
    blocking(move || {
        trust::act(&path)?;
        platform::wait_for_shell_path();
        commit::reword(&path, &sha, &message)
    }).await
}

#[tauri::command]
async fn reword_info(path: String, sha: String) -> GitResult<commit::RewordInfo> {
    blocking(move || Ok(commit::reword_info(&path, &sha))).await
}

#[tauri::command]
async fn ai_message_for_commit(state: State<'_, AppState>, path: String, sha: String) -> GitResult<ai::Drafted> {
    let s = settings_now(&state);
    blocking(move || ai::message_for_commit(&s, &path, &sha)).await
}

#[tauri::command]
async fn commit_pushed(path: String, sha: String) -> GitResult<bool> {
    blocking(move || Ok(commit::is_pushed(&path, &sha))).await
}

#[tauri::command]
fn layout_report(text: String) {
    eprintln!("{text}");
}

#[tauri::command]
async fn stage_files(path: String, files: Vec<String>) -> GitResult<()> {
    blocking(move || {
        trust::act(&path)?;
        commit::stage(&path, &files)
    }).await
}

#[tauri::command]
async fn conflict_markers(path: String, files: Vec<String>) -> GitResult<Vec<String>> {
    blocking(move || Ok(commit::conflict_markers(&path, &files))).await
}

#[tauri::command]
async fn unstage_files(path: String, files: Vec<String>) -> GitResult<()> {
    blocking(move || {
        trust::act(&path)?;
        commit::unstage(&path, &files)
    }).await
}

#[tauri::command]
async fn commit_changes(path: String, message: String, amend: bool) -> GitResult<String> {
    blocking(move || {
        trust::act(&path)?;
        platform::wait_for_shell_path();
        commit::commit(&path, &message, amend)
    }).await
}

#[tauri::command]
async fn last_commit_message(path: String) -> GitResult<String> {
    blocking(move || commit::last_message(&path)).await
}

#[tauri::command]
async fn list_tags(path: String) -> GitResult<Vec<tags::Tag>> {
    blocking(move || tags::list(&path)).await
}

#[tauri::command]
async fn list_releases(path: String) -> GitResult<Vec<tags::Release>> {
    blocking(move || tags::releases(&path)).await
}

#[tauri::command]
async fn commit_avatars(path: String) -> GitResult<std::collections::HashMap<String, String>> {
    blocking(move || acct::commit_avatars(&path)).await
}

#[tauri::command]
async fn connection_repos(id: String) -> GitResult<Vec<manage::RemoteRepo>> {
    blocking(move || acct::repos(&id)).await
}

#[tauri::command]
async fn list_profiles() -> GitResult<Vec<profiles::Profile>> {
    blocking(|| {
        let home = home_dir();
        profiles::list(&profiles::global_config_path(&home), &home)
    })
    .await
}

#[tauri::command]
async fn save_profile(input: profiles::ProfileInput) -> GitResult<profiles::Profile> {
    blocking(move || {
        let home = home_dir();
        profiles::save(&profiles::global_config_path(&home), &home, &input)
    })
    .await
}

#[tauri::command]
async fn delete_profile(id: String) -> GitResult<()> {
    blocking(move || {
        let home = home_dir();
        profiles::delete(&profiles::global_config_path(&home), &home, &id)
    })
    .await
}

#[tauri::command]
async fn repo_identity(path: String) -> GitResult<repo::Identity> {
    blocking(move || Ok(repo::identity(&path))).await
}

#[tauri::command]
async fn pull_request_url(path: String, base: String, head: String) -> GitResult<String> {
    blocking(move || repo::pull_request_url(&path, &base, &head)).await
}

#[tauri::command]
fn open_in(app: String, path: String) -> GitResult<()> {
    repo::open_in(&app, &path)
}

#[tauri::command]
fn repo_name(path: String) -> String {
    repo::display_name(&path)
}

/// The macOS menu bar: Settings… (⌘,) and Check for Updates… in the app menu,
/// plus the standard Edit menu so copy and paste work in text fields.
#[cfg(target_os = "macos")]
fn app_menu(app: &AppHandle, language: &str) -> tauri::Result<()> {
    use tauri::menu::{MenuBuilder, MenuItemBuilder, SubmenuBuilder};
    let w = i18n::menu(language);
    let settings = MenuItemBuilder::with_id("settings", w.settings).accelerator("CmdOrCtrl+,").build(app)?;
    let updates = MenuItemBuilder::with_id("updates", w.updates).build(app)?;
    let refresh = MenuItemBuilder::with_id("refresh", w.refresh).accelerator("CmdOrCtrl+R").build(app)?;
    let find = MenuItemBuilder::with_id("find", w.find).accelerator("CmdOrCtrl+F").build(app)?;
    let app_sub = SubmenuBuilder::new(app, "RepoDeck")
        .about_with_text(w.about, None)
        .item(&updates)
        .separator()
        .item(&settings)
        .separator()
        .services_with_text(w.services)
        .separator()
        .hide_with_text(w.hide)
        .hide_others_with_text(w.hide_others)
        .show_all_with_text(w.show_all)
        .separator()
        .quit_with_text(w.quit)
        .build()?;
    let edit = SubmenuBuilder::new(app, w.edit)
        .undo_with_text(w.undo)
        .redo_with_text(w.redo)
        .separator()
        .cut_with_text(w.cut)
        .copy_with_text(w.copy)
        .paste_with_text(w.paste)
        .select_all_with_text(w.select_all)
        .separator()
        .item(&find)
        .build()?;
    let view = SubmenuBuilder::new(app, w.view).item(&refresh).separator().fullscreen_with_text(w.fullscreen).build()?;
    let window = SubmenuBuilder::new(app, w.window)
        .minimize_with_text(w.minimize)
        .maximize_with_text(w.zoom)
        .separator()
        .close_window_with_text(w.close)
        .build()?;
    let menu = MenuBuilder::new(app).items(&[&app_sub, &edit, &view, &window]).build()?;
    app.set_menu(menu)?;
    Ok(())
}

/// The menu bar in the app's language; the page knows which one "system" is.
#[tauri::command]
fn menu_language(app: AppHandle, language: String) -> GitResult<()> {
    #[cfg(target_os = "macos")]
    {
        let handle = app.clone();
        // menus belong to the main thread
        app.run_on_main_thread(move || {
            let _ = app_menu(&handle, &language);
        })
        .map_err(|e| GitError::Failed(e.to_string()))?;
    }
    #[cfg(not(target_os = "macos"))]
    let _ = (app, language);
    Ok(())
}

/// The window shows the app and nothing else: a link dropped on it, or opened
/// from the system's menu, must not put a website in its place.
fn stay_home<R: tauri::Runtime>() -> tauri::plugin::TauriPlugin<R> {
    tauri::plugin::Builder::new("stay-home").on_navigation(|_, url| is_home(url.scheme(), url.host_str())).build()
}

fn is_home(scheme: &str, host: Option<&str>) -> bool {
    match scheme {
        "tauri" => host == Some("localhost"), // macOS
        "http" | "https" => host == Some("tauri.localhost") || (cfg!(dev) && host == Some("localhost")), // Windows
        _ => false,
    }
}

#[cfg(test)]
mod window_tests {
    #[test]
    fn the_window_never_leaves_the_app() {
        use super::is_home;
        assert!(is_home("tauri", Some("localhost")) && is_home("http", Some("tauri.localhost")) && is_home("https", Some("tauri.localhost")));
        for (s, h) in [("https", Some("evil.test")), ("https", Some("tauri.localhost.evil.test")), ("file", None), ("data", None), ("tauri", Some("evil"))] {
            assert!(!is_home(s, h), "{s} {h:?}");
        }
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    platform::learn_shell_path();
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(stay_home())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .setup(|app| {
            let settings = config::load(config_dir(app.handle()));
            #[cfg(target_os = "macos")]
            {
                app_menu(app.handle(), &settings.language)?;
                app.on_menu_event(|app, event| {
                    let id = event.id().0.as_str();
                    if matches!(id, "settings" | "updates" | "refresh" | "find") {
                        let _ = tauri::Emitter::emit(app, "menu", id);
                    }
                });
            }
            #[cfg(windows)]
            std::thread::spawn(|| platform::sweep_installers(&std::env::temp_dir(), std::time::Duration::from_secs(3600)));
            app.manage(AppState { settings: Mutex::new(settings) });
            app.manage(watch::RepoWatch::default());
            // REPODECK_LAYOUT_CHECK=1: every 15 s the page reports overflowing and
            // overlapping elements (written to stderr). For checking the UI by hand.
            if std::env::var_os("REPODECK_LAYOUT_CHECK").is_some() {
                let handle = app.handle().clone();
                std::thread::spawn(move || loop {
                    std::thread::sleep(std::time::Duration::from_secs(15));
                    let _ = tauri::Emitter::emit(&handle, "layout-check", ());
                });
            }
            // REPODECK_WINDOW=1100x720: open at that size (layout checks)
            if let Some((w, h)) = std::env::var("REPODECK_WINDOW").ok().and_then(|v| {
                let (w, h) = v.split_once('x')?;
                Some((w.parse::<f64>().ok()?, h.parse::<f64>().ok()?))
            }) {
                if let Some(win) = app.get_webview_window("main") {
                    let _ = win.set_size(tauri::LogicalSize::new(w, h));
                }
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_settings,
            save_settings,
            menu_language,
            scan_repos,
            repo_statuses,
            repo_status,
            load_graph,
            divergence,
            trust_findings,
            trust_list,
            trust_add,
            trust_remove,
            list_branches,
            commit_detail,
            commit_file_diff,
            file_history,
            file_blame,
            worktree_file_diff,
            git_action,
            pull_request_url,
            repo_identity,
            list_profiles,
            list_connections,
            cli_accounts,
            gh_switch,
            commit_avatars,
            pr_list,
            pr_site,
            commit_url,
            watch_repo,
            agent_sessions,
            agent_tools,
            agent_start,
            save_patch,
            jira_my_issues,
            jira_issue,
            list_tags,
            stage_files,
            layout_report,
            revert_commit,
            discard_changes,
            stash_list,
            ssh_info,
            ssh_use,
            ssh_remove,
            ssh_add_to_account,
            stash_push,
            stash_apply,
            stash_drop,
            worktree_list,
            worktree_add,
            worktree_remove,
            reword_commit,
            commit_pushed,
            reword_info,
            ai_message_for_commit,
            ai_status,
            ai_set_key,
            ai_test,
            ai_commit_message,
            ai_pr_text,
            ai_review_staged,
            ai_review_pull,
            account_profile,
            unstage_files,
            conflict_markers,
            commit_changes,
            last_commit_message,
            list_releases,
            pr_detail,
            pr_create,
            pr_merge,
            pr_close,
            pr_comment,
            pr_checkout,
            device_start,
            device_poll,
            connect_token,
            connect_cli,
            disconnect,
            connection_repos,
            clone_repo,
            suggest_repo_name,
            init_repo,
            find_repo_root,
            github_repos,
            save_profile,
            delete_profile,
            open_in,
            repo_name,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
