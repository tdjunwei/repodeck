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
