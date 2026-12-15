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

/// A folder for Windows Terminal's command line, where ";" starts another command.
#[cfg(any(windows, test))]
fn wt_dir(dir: &str) -> String {
    dir.replace('/', "\\").replace(';', "\\;")
}

/// Windows Terminal in `dir`, else a plain console. The folder never passes
/// through cmd.exe, which would run what follows an "&" in its name.
#[cfg(windows)]
fn windows_terminal(dir: &str, run: &[&str]) -> std::io::Result<()> {
    use std::os::windows::process::CommandExt;
    const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;
    let mut wt = Command::new("wt.exe");
    wt.args(["-d", &wt_dir(dir)]).args(run);
    if quiet(&mut wt).status().is_ok_and(|s| s.success()) {
        return Ok(());
    }
    let mut c = Command::new("cmd.exe");
    c.args(run.iter().skip(1)).current_dir(dir).env("PATH", search_path()).creation_flags(CREATE_NEW_CONSOLE);
    c.spawn().map(|_| ())
}

/// Open a folder in VS Code, a terminal, or the file manager.
#[cfg(windows)]
pub fn open_in(app: &str, path: &str) -> std::io::Result<bool> {
    let native = path.replace('/', "\\");
    match app {
        "vscode" => {
            // named in full, so that Rust escapes the folder for a batch file
            let mut dirs: Vec<PathBuf> = std::env::split_paths(&search_path()).filter(|d| d.is_absolute()).collect();
            dirs.extend(std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("Programs/Microsoft VS Code/bin")));
            let code = dirs
                .iter()
                .map(|d| d.join("code.cmd"))
                .find(|p| p.is_file())
                .ok_or_else(|| std::io::Error::other("VS Code's \"code\" command was not found."))?;
            Ok(quiet(Command::new(code).arg(&native)).status()?.success())
        }
        "terminal" => windows_terminal(path, &[]).map(|_| true),
        _ => {
            // explorer exits 1 even on success
            quiet(Command::new("explorer").arg(&native)).status()?;
            Ok(true)
        }
    }
}

/// Open a folder in VS Code, a terminal, or the file manager.
#[cfg(not(windows))]
pub fn open_in(app: &str, path: &str) -> std::io::Result<bool> {
    let mut cmd;
    if cfg!(target_os = "macos") {
        cmd = Command::new("/usr/bin/open");
        match app {
            "vscode" => cmd.args(["-a", "Visual Studio Code", path]),
            "terminal" => cmd.args(["-a", "Terminal", path]),
            _ => cmd.arg(path),
        };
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

/// The script a terminal runs: go to `dir`, run `line`, then stay open in a shell.
pub fn terminal_script(dir: &str, line: &str) -> String {
    let q = |s: &str| format!("'{}'", s.replace('\'', "'\\''"));
    format!("#!/bin/zsh -l\ncd {} || exit 1\nclear\n{line}\nexec \"${{SHELL:-/bin/zsh}}\" -l\n", q(dir))
}

/// Open the user's terminal in `dir` and run `line` there (an agent CLI).
#[cfg(target_os = "macos")]
pub fn run_in_terminal(dir: &str, line: &str) -> std::io::Result<()> {
    // a .command file opens in Terminal without asking for automation rights
    use std::os::unix::fs::PermissionsExt;
    let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    let f = std::env::temp_dir().join(format!("repodeck-agent-{n}.command"));
    std::fs::write(&f, terminal_script(dir, line))?;
    std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o700))?;
    let ok = Command::new("/usr/bin/open").args(["-a", "Terminal"]).arg(&f).status()?.success();
    if ok { Ok(()) } else { Err(std::io::Error::other("Terminal didn't open")) }
}

/// Open the user's terminal in `dir` and run `line` there (an agent CLI).
#[cfg(windows)]
pub fn run_in_terminal(dir: &str, line: &str) -> std::io::Result<()> {
    windows_terminal(dir, &["cmd", "/k", line])
}

/// Open the user's terminal in `dir` and run `line` there (an agent CLI).
#[cfg(not(any(target_os = "macos", windows)))]
pub fn run_in_terminal(dir: &str, line: &str) -> std::io::Result<()> {
    let script = format!("cd '{}' && {line}; exec \"${{SHELL:-sh}}\"", dir.replace('\'', "'\\''"));
    quiet(Command::new("x-terminal-emulator").args(["-e", "sh", "-c", &script])).status()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terminal_script_goes_to_the_folder_runs_and_stays() {
        let s = terminal_script("/w/it's here", "'/bin/claude' --resume abc");
        assert!(s.starts_with("#!/bin/zsh -l\n"));
        assert!(s.contains("cd '/w/it'\\''s here' || exit 1"), "{s}");
        assert!(s.contains("\n'/bin/claude' --resume abc\n"));
        assert!(s.trim_end().ends_with("-l"), "a shell stays open afterwards");
    }

    #[test]
    fn a_folder_name_cannot_start_a_second_terminal_command() {
        assert_eq!(wt_dir("C:/code/a;calc & b"), r"C:\code\a\;calc & b");
    }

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
