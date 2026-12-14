//! Small JSON settings file in the app's config folder.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// Folders scanned for git repos.
    pub roots: Vec<String>,
    /// How many folder levels below each root to look for repos.
    pub scan_depth: usize,
    /// Repos the user pinned to the top of the list.
    pub pinned: Vec<String>,
    /// Last repo that was open.
    pub last_repo: Option<String>,
    /// Commits loaded per graph.
    pub graph_limit: usize,
    /// Repos added with Browse/Clone/Init that live outside the scanned folders.
    pub extra_repos: Vec<String>,
    /// How the repo list is grouped: "folder", "custom" or "profile".
    pub group_mode: String,
    /// User-made groups, in display order (used when group_mode is "custom").
    pub custom_groups: Vec<CustomGroup>,
    /// The profile chosen in the switcher (its config file path); None = Default.
    pub current_profile: Option<String>,
    /// Repo list shows "all" repos or only the current profile's ("profile").
    pub list_scope: String,
    /// Also make the profile's GitHub account gh's active one when switching.
    pub switch_gh_with_profile: bool,
    /// Load author pictures from GitHub / Gravatar (sends a hash of the email);
    /// off: coloured initials only.
    pub remote_avatars: bool,
    /// AI provider: "auto", "claude" (Claude Code CLI), "codex" (Codex CLI),
    /// "anthropic" or "openai" (API key in the Keychain).
    pub ai_provider: String,
    /// Model name; empty = the provider's default.
    pub ai_model: String,
    /// Extra file patterns never sent to AI (beyond the built-in secrets list).
    pub ai_excludes: Vec<String>,
    /// Profiles (config file paths) where AI is off. AI is on everywhere else.
    pub ai_off_profiles: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct CustomGroup {
    pub id: String,
    pub name: String,
    pub repos: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            // empty until the user picks folders on first run
            roots: vec![],
            scan_depth: 3,
            pinned: vec![],
            last_repo: None,
            graph_limit: 1500,
            extra_repos: vec![],
            group_mode: "folder".into(),
            custom_groups: vec![],
            current_profile: None,
            list_scope: "all".into(),
            switch_gh_with_profile: false,
            remote_avatars: true,
            ai_provider: "auto".into(),
            ai_model: String::new(),
            ai_excludes: vec![],
            ai_off_profiles: vec![],
        }
    }
}

pub fn path(dir: PathBuf) -> PathBuf {
    dir.join("settings.json")
}

pub fn load(dir: PathBuf) -> Settings {
    fs::read_to_string(path(dir))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save(dir: PathBuf, settings: &Settings) -> std::io::Result<()> {
    fs::create_dir_all(&dir)?;
    let json = serde_json::to_string_pretty(settings).expect("settings serialize");
    fs::write(path(dir), json)
}
