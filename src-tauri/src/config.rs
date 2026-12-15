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
    /// Repo paths in the order the user dragged them into (new repos go after).
    pub repo_order: Vec<String>,
    /// Folder / profile group keys in the user's order.
    pub group_order: Vec<String>,
    /// The profile chosen in the switcher (its config file path); None = Default.
    pub current_profile: Option<String>,
    /// Repo list shows "all" repos or only the current profile's ("profile").
    pub list_scope: String,
    /// Also make the profile's GitHub account gh's active one when switching.
    pub switch_gh_with_profile: bool,
    /// Load author pictures from GitHub / Gravatar (sends a hash of the email);
    /// off: coloured initials only.
    pub remote_avatars: bool,
    /// Ask before discarding changes (all of them or one file).
    pub confirm_discard: bool,
    /// AI provider: "auto", "claude" (Claude Code CLI), "codex" (Codex CLI),
    /// "anthropic" or "openai" (API key in the Keychain).
    pub ai_provider: String,
    /// Model name; empty = the provider's default.
    pub ai_model: String,
    /// Extra file patterns never sent to AI (beyond the built-in secrets list).
    pub ai_excludes: Vec<String>,
    /// Profiles (config file paths) where AI is off. AI is on everywhere else.
    pub ai_off_profiles: Vec<String>,
    /// Text and UI size, 1.0 = 100%. Kept between UI_SCALE_MIN and UI_SCALE_MAX.
    pub ui_scale: f64,
    /// Unannounced integrations (GitHub Enterprise Server, GitLab Self-Managed,
    /// Bitbucket, Azure DevOps, Jira). Switched in Settings → About.
    pub experimental: bool,
    /// The app's language: "system", or one of i18n::LANGUAGES.
    pub language: String,
}

/// Bigger than this and the panes no longer fit a laptop screen.
pub const UI_SCALE_MAX: f64 = 1.2;
pub const UI_SCALE_MIN: f64 = 0.85;

impl Settings {
    /// Values a hand-edited or older settings file may get wrong.
    pub fn normalize(mut self) -> Self {
        if !self.ui_scale.is_finite() || self.ui_scale <= 0.0 {
            self.ui_scale = 1.0;
        }
        self.ui_scale = self.ui_scale.clamp(UI_SCALE_MIN, UI_SCALE_MAX);
        if !crate::i18n::LANGUAGES.contains(&self.language.as_str()) {
            self.language = "system".into();
        }
        self
    }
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
            repo_order: vec![],
            group_order: vec![],
            current_profile: None,
            list_scope: "all".into(),
            switch_gh_with_profile: false,
            remote_avatars: true,
            confirm_discard: true,
            ai_provider: "auto".into(),
            ai_model: String::new(),
            ai_excludes: vec![],
            ai_off_profiles: vec![],
            ui_scale: 1.0,
            experimental: false,
            language: "system".into(),
        }
    }
}

pub fn path(dir: PathBuf) -> PathBuf {
    dir.join("settings.json")
}

fn beside(dir: &std::path::Path, ending: &str) -> PathBuf {
    dir.join(format!("settings.json.{ending}"))
}

/// The settings; when the file is damaged, the ones before it. A damaged file is
/// kept next to it rather than overwritten by the next save.
pub fn load(dir: PathBuf) -> Settings {
    let read = |p: &std::path::Path| fs::read_to_string(p).ok().and_then(|s| serde_json::from_str::<Settings>(&s).ok());
    let file = path(dir.clone());
    if let Some(s) = read(&file) {
        return s.normalize();
    }
    if file.exists() {
        let _ = fs::rename(&file, beside(&dir, "damaged"));
    }
    read(&beside(&dir, "bak")).unwrap_or_default().normalize()
}

/// Written beside and moved into place, so a crash never leaves half a file;
/// the previous settings stay as settings.json.bak.
pub fn save(dir: PathBuf, settings: &Settings) -> std::io::Result<()> {
    use std::io::Write;
    fs::create_dir_all(&dir)?;
    let json = serde_json::to_string_pretty(settings).expect("settings serialize");
    let file = path(dir.clone());
    let new = beside(&dir, "new");
    let mut f = fs::File::create(&new)?;
    f.write_all(json.as_bytes())?;
    f.sync_all()?;
    drop(f);
    if file.exists() {
        let _ = fs::copy(&file, beside(&dir, "bak"));
    }
    fs::rename(new, file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ui_scale_stays_in_range_and_defaults_to_100_percent() {
        let s = |v: f64| Settings { ui_scale: v, ..Settings::default() }.normalize().ui_scale;
        assert_eq!(Settings::default().ui_scale, 1.0);
        assert_eq!(s(1.15), 1.15);
        assert_eq!(s(3.0), UI_SCALE_MAX);
        assert_eq!(s(0.2), UI_SCALE_MIN);
        assert_eq!(s(f64::NAN), 1.0);
        assert_eq!(s(0.0), 1.0);
    }

    #[test]
    fn a_damaged_settings_file_falls_back_to_the_previous_one_and_is_kept() {
        let dir = crate::profiles::testutil::home();
        let with = |root: &str| Settings { roots: vec![root.into()], ..Settings::default() };
        assert!(load(dir.clone()).roots.is_empty(), "first start");
        save(dir.clone(), &with("/one")).unwrap();
        save(dir.clone(), &with("/two")).unwrap();
        assert_eq!(load(dir.clone()).roots, vec!["/two"]);
        std::fs::write(path(dir.clone()), r#"{"roots":["/tw"#).unwrap();
        assert_eq!(load(dir.clone()).roots, vec!["/one"]);
        assert_eq!(std::fs::read_to_string(dir.join("settings.json.damaged")).unwrap(), r#"{"roots":["/tw"#);
        save(dir.clone(), &with("/three")).unwrap();
        assert_eq!(load(dir).roots, vec!["/three"]);
    }

    #[test]
    fn an_old_settings_file_without_ui_scale_loads_at_100_percent() {
        let dir = crate::profiles::testutil::home();
        std::fs::write(path(dir.clone()), r#"{"roots":["/w"],"uiScale":9}"#).unwrap();
        assert_eq!(load(dir.clone()).ui_scale, UI_SCALE_MAX);
        std::fs::write(path(dir.clone()), r#"{"roots":["/w"]}"#).unwrap();
        assert_eq!(load(dir).ui_scale, 1.0);
    }

    #[test]
    fn the_language_is_kept_and_an_old_or_odd_settings_file_follows_the_system() {
        let dir = crate::profiles::testutil::home();
        let with = |json: &str| {
            std::fs::write(path(dir.clone()), json).unwrap();
            load(dir.clone())
        };
        let old = with(r#"{"roots":["/w"],"uiScale":1.1}"#);
        assert_eq!((old.language.as_str(), old.roots.len(), old.ui_scale), ("system", 1, 1.1));
        assert_eq!(with(r#"{"roots":["/w"],"language":"tlh"}"#).language, "system");
        for l in crate::i18n::LANGUAGES {
            save(dir.clone(), &Settings { language: l.into(), ..Settings::default() }).unwrap();
            assert_eq!(load(dir.clone()).language, l);
        }
    }
}
