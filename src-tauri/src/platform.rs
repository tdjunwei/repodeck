//! Everything that differs between macOS and Windows (and other Unixes).

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;

/// App identifier; also the Keychain / Credential Manager service name.
pub const APP_ID: &str = "dev.repodeck.app";

/// A path as RepoDeck passes it around: forward slashes on every platform.
/// git accepts "C:/Users/me/code" on Windows, and the UI splits paths on "/".
pub fn slash(p: &Path) -> String {
    let s = p.to_string_lossy();
    if cfg!(windows) { s.replace('\\', "/") } else { s.into_owned() }
}

pub fn home_dir() -> PathBuf {
    let var = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    std::env::var_os(var)
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/"))
}

/// Where Tauri keeps the app's config; the credential helper must find the
/// same folder without Tauri running.
pub fn config_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("REPODECK_CONFIG_DIR") {
        return PathBuf::from(d);
    }
    if cfg!(target_os = "macos") {
        home_dir().join("Library/Application Support").join(APP_ID)
    } else if cfg!(windows) {
        std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| home_dir().join("AppData/Roaming"))
            .join(APP_ID)
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home_dir().join(".config"))
            .join(APP_ID)
    }
}

/// Folders a GUI app does not inherit on macOS but where Homebrew puts tools.
fn extra_bin_dirs() -> &'static [&'static str] {
    if cfg!(target_os = "macos") { &["/opt/homebrew/bin", "/usr/local/bin"] } else { &[] }
}

/// PATH for child processes: the inherited PATH plus Homebrew folders on macOS.
pub fn search_path() -> OsString {
    let mut dirs: Vec<PathBuf> = extra_bin_dirs().iter().map(PathBuf::from).collect();
    if let Some(p) = std::env::var_os("PATH") {
        dirs.extend(std::env::split_paths(&p));
    }
    std::env::join_paths(dirs).unwrap_or_default()
}

/// The command to run for a CLI tool (git, gh, glab).
pub fn tool(name: &str) -> String {
    for d in extra_bin_dirs() {
        let p = Path::new(d).join(name);
        if p.exists() {
            return p.to_string_lossy().into_owned();
        }
    }
    name.to_string()
}

/// Don't flash a console window for each child process on Windows.
pub fn quiet(cmd: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd.env("PATH", search_path());
    cmd
}

/// Open a folder in VS Code, a terminal, or the file manager.
pub fn open_in(app: &str, path: &str) -> std::io::Result<bool> {
    let mut cmd;
    if cfg!(target_os = "macos") {
        cmd = Command::new("/usr/bin/open");
        match app {
            "vscode" => cmd.args(["-a", "Visual Studio Code", path]),
            "terminal" => cmd.args(["-a", "Terminal", path]),
            _ => cmd.arg(path),
        };
    } else if cfg!(windows) {
        let native = path.replace('/', "\\");
        match app {
            "vscode" => {
                cmd = Command::new("cmd");
                cmd.args(["/C", "code", &native]);
            }
            "terminal" => {
                // Windows Terminal when present, else a plain console in that folder
                cmd = Command::new("cmd");
                cmd.args(["/C", "start", "", "/D", &native, "wt.exe", "-d", &native]);
                if !quiet(&mut cmd).status().map(|s| s.success()).unwrap_or(false) {
                    cmd = Command::new("cmd");
                    cmd.args(["/C", "start", "", "/D", &native, "cmd.exe"]);
                } else {
                    return Ok(true);
                }
            }
            _ => {
                cmd = Command::new("explorer");
                cmd.arg(&native);
                // explorer exits 1 even on success
                quiet(&mut cmd).status()?;
                return Ok(true);
            }
        }
    } else {
        cmd = Command::new(match app {
            "vscode" => "code",
            "terminal" => "x-terminal-emulator",
            _ => "xdg-open",
        });
        cmd.arg(path);
    }
    Ok(quiet(&mut cmd).status()?.success())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slash_keeps_unix_paths_and_is_idempotent() {
        assert_eq!(slash(Path::new("/a/b c/d")), "/a/b c/d");
        assert_eq!(slash(Path::new(&slash(Path::new("/x/y")))), "/x/y");
    }

    #[cfg(windows)]
    #[test]
    fn slash_turns_backslashes_forward_on_windows() {
        assert_eq!(slash(Path::new(r"C:\Users\me\code")), "C:/Users/me/code");
    }

    #[test]
    fn search_path_contains_inherited_path() {
        let p = search_path();
        let dirs: Vec<PathBuf> = std::env::split_paths(&p).collect();
        if let Some(orig) = std::env::var_os("PATH") {
            for d in std::env::split_paths(&orig) {
                assert!(dirs.contains(&d));
            }
        }
    }
}
