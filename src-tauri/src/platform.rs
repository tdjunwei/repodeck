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
    if cfg!(windows) { plain(&s).replace('\\', "/") } else { s.into_owned() }
}

/// Windows' long spelling of a path (what canonicalize gives back), or one
/// RepoDeck saved that way, as people write it: no "\\\\?\\" in front.
fn plain(p: &str) -> String {
    for (long, short) in [(r"\\?\UNC\", r"\\"), ("//?/UNC/", "//"), (r"\\?\", ""), ("//?/", "")] {
        if let Some(rest) = p.strip_prefix(long) {
            return format!("{short}{rest}");
        }
    }
    p.to_string()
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

/// PATH for child processes: what the user's own shell has, the inherited PATH,
/// and Homebrew's folders on macOS.
pub fn search_path() -> OsString {
    merged_path(SHELL_PATH.get().cloned().flatten(), std::env::var_os("PATH"))
}

fn merged_path(shell: Option<OsString>, inherited: Option<OsString>) -> OsString {
    let mut dirs: Vec<PathBuf> = vec![];
    let homebrew = extra_bin_dirs().iter().map(PathBuf::from);
    let from = |p: &Option<OsString>| p.as_ref().map(|p| std::env::split_paths(p).collect::<Vec<_>>()).unwrap_or_default();
    for d in from(&shell).into_iter().chain(homebrew).chain(from(&inherited)) {
        if !d.as_os_str().is_empty() && !dirs.contains(&d) {
            dirs.push(d);
        }
    }
    std::env::join_paths(dirs).unwrap_or_default()
}

// An app opened from the Dock gets a bare PATH, without what ~/.zshrc adds (nvm,
// volta, pyenv…). Commit hooks then can't find node. So ask the user's shell once.

/// The shell's PATH once it has answered; None when it couldn't be read.
static SHELL_PATH: std::sync::OnceLock<Option<OsString>> = std::sync::OnceLock::new();
/// Shells with slow startup files get this long.
const SHELL_PATIENCE: std::time::Duration = std::time::Duration::from_secs(10);

/// Ask the shell in the background, when the app starts.
pub fn learn_shell_path() {
    if cfg!(windows) {
        let _ = SHELL_PATH.set(None); // apps get the user's whole PATH there
        return;
    }
    std::thread::spawn(|| {
        let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/zsh".into());
        let _ = SHELL_PATH.set(ask_shell_path(&shell, SHELL_PATIENCE));
    });
}

/// Before anything that runs hooks: wait for the shell's answer (normally long there).
pub fn wait_for_shell_path() {
    let until = std::time::Instant::now() + SHELL_PATIENCE;
    while SHELL_PATH.get().is_none() && !cfg!(test) && std::time::Instant::now() < until {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// PATH as an interactive login shell sets it up. Startup files may print
/// anything, so the answer sits between marks; a shell that hangs is stopped.
fn ask_shell_path(shell: &str, patience: std::time::Duration) -> Option<OsString> {
    use std::io::Read;
    const MARK: &str = "__repodeck_env__";
    let mut cmd = Command::new(shell);
    cmd.args(["-i", "-l", "-c", &format!("echo {MARK}; /usr/bin/env; echo {MARK}")])
        // startup files can check this to skip things like starting tmux
        .env("REPODECK_RESOLVING_ENVIRONMENT", "1")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null());
    #[cfg(unix)]
    {
        // its own process group: no job control messing with ours, and all of it can be stopped
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    let mut child = cmd.spawn().ok()?;
    let mut out = child.stdout.take()?;
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        // something left running in the background may keep the pipe open: stop at the second mark
        let mut seen: Vec<u8> = vec![];
        let mut buf = [0u8; 4096];
        while let Ok(n) = out.read(&mut buf) {
            if n == 0 {
                break;
            }
            seen.extend_from_slice(&buf[..n]);
            if String::from_utf8_lossy(&seen).matches(MARK).count() >= 2 {
                break;
            }
        }
        let _ = tx.send(seen);
    });
    let seen = rx.recv_timeout(patience).ok();
    let _ = child.kill();
    let _ = child.wait();
    let text = String::from_utf8(seen?).ok()?;
    let env = text.split(MARK).nth(1)?;
    env.lines().find_map(|l| l.strip_prefix("PATH=")).filter(|p| !p.is_empty()).map(OsString::from)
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
/// `line` is a command to run there. `wt` is Windows Terminal (tests put a stand-in).
#[cfg(windows)]
fn windows_terminal(wt: &str, dir: &str, line: Option<&str>) -> std::io::Result<()> {
    use std::os::windows::process::CommandExt;
    const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;
    let mut t = Command::new(wt);
    t.args(["-d", &wt_dir(dir)]);
    if let Some(line) = line {
        t.args(["cmd", "/k", line]);
    }
    if quiet(&mut t).status().is_ok_and(|s| s.success()) {
        return Ok(());
    }
    let mut c = Command::new("cmd.exe");
    if let Some(line) = line {
        // cmd takes off the outer quotes and runs the rest as typed; the usual
        // escaping (\") means nothing to it
        c.raw_arg(format!("/k \"{line}\""));
    }
    c.current_dir(dir).env("PATH", search_path()).creation_flags(CREATE_NEW_CONSOLE);
    c.spawn().map(|_| ())
}

/// VS Code's `code` command in the first of `dirs` that has it. Started by its full
/// name, so that Rust escapes the folder for a batch file.
#[cfg(windows)]
fn vs_code(dirs: &[PathBuf], dir: &str) -> std::io::Result<bool> {
    let code = dirs
        .iter()
        .map(|d| d.join("code.cmd"))
        .find(|p| p.is_file())
        .ok_or_else(|| std::io::Error::other("VS Code's \"code\" command was not found."))?;
    Ok(quiet(Command::new(code).arg(dir)).status()?.success())
}

/// Open a folder in VS Code, a terminal, or the file manager.
#[cfg(windows)]
pub fn open_in(app: &str, path: &str) -> std::io::Result<bool> {
    let native = path.replace('/', "\\");
    match app {
        "vscode" => {
            let mut dirs: Vec<PathBuf> = std::env::split_paths(&search_path()).filter(|d| d.is_absolute()).collect();
            dirs.extend(std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("Programs/Microsoft VS Code/bin")));
            vs_code(&dirs, &native)
        }
        "terminal" => windows_terminal("wt.exe", path, None).map(|_| true),
        _ => {
            // explorer exits 1 even on success
            quiet(Command::new("explorer").arg(&native)).status()?;
            Ok(true)
        }
    }
}

/// Would macOS take this folder for an app or another kind of document?
#[cfg(not(windows))]
fn may_be_bundle(path: &std::path::Path) -> bool {
    let inner = path.file_name().map(|n| n.to_string_lossy().trim_start_matches('.').contains('.')).unwrap_or(true);
    inner || path.join("Contents").exists()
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
            // macOS starts a folder that is an app; that one is only shown
            _ if may_be_bundle(std::path::Path::new(path)) => cmd.args(["-R", path]),
            _ => cmd.args(["-a", "Finder", path]),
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
    windows_terminal("wt.exe", dir, Some(line))
}

/// Open the user's terminal in `dir` and run `line` there (an agent CLI).
#[cfg(not(any(target_os = "macos", windows)))]
pub fn run_in_terminal(dir: &str, line: &str) -> std::io::Result<()> {
    let script = format!("cd '{}' && {line}; exec \"${{SHELL:-sh}}\"", dir.replace('\'', "'\\''"));
    quiet(Command::new("x-terminal-emulator").args(["-e", "sh", "-c", &script])).status()?;
    Ok(())
}

/// The updater leaves the folder of each installer it ran on Windows in the
/// temporary folder ("RepoDeck-0.4.11-updater-x1Y2z3"). Delete the ones at rest.
#[cfg(any(windows, test))]
pub fn sweep_installers(temp: &Path, rested: std::time::Duration) {
    for e in std::fs::read_dir(temp).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        let ours = name.strip_prefix("RepoDeck-").and_then(|n| n.split_once("-updater-")).is_some_and(|(version, rest)| {
            version.starts_with(|c: char| c.is_ascii_digit()) && !rest.is_empty() && rest.chars().all(|c| c.is_ascii_alphanumeric())
        });
        // the entry itself, so a link to a folder elsewhere is none of ours
        let Ok(meta) = e.metadata() else { continue };
        if ours && meta.is_dir() && meta.modified().ok().and_then(|m| m.elapsed().ok()).is_some_and(|a| a >= rested) {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}

#[cfg(test)]
mod sweep_tests {
    #[test]
    fn only_old_installer_folders_of_repodeck_are_deleted() {
        let t = crate::profiles::testutil::home();
        let make = |n: &str| {
            std::fs::create_dir_all(t.join(n)).unwrap();
            std::fs::write(t.join(n).join("setup.exe"), "x").unwrap();
        };
        let ours = "RepoDeck-0.4.11-updater-lsJaeo";
        let others = ["RepoDeck-0.4.11-updater-", "RepoDeck-notes-updater-abc", "RepoDeck-0.4.11", "Other-1.0-updater-abc", "repodeck-ai-1-2"];
        make(ours);
        others.iter().for_each(|n| make(n));
        super::sweep_installers(&t, std::time::Duration::from_secs(3600));
        assert!(t.join(ours).exists(), "an installer may still be running");
        super::sweep_installers(&t, std::time::Duration::ZERO);
        assert!(!t.join(ours).exists());
        assert!(others.iter().all(|n| t.join(n).join("setup.exe").exists()));
    }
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

    /// A folder whose name would run a command if cmd.exe ever read it as one.
    #[cfg(windows)]
    fn awkward_folder() -> (PathBuf, PathBuf) {
        let base = crate::profiles::testutil::home();
        let dir = base.join("a&mkdir pwned & 100% (b)");
        std::fs::create_dir_all(&dir).unwrap();
        (base, dir)
    }
    #[cfg(windows)]
    fn wait_for(f: &Path) -> String {
        for _ in 0..200 {
            if let Ok(s) = std::fs::read_to_string(f) {
                if !s.trim().is_empty() {
                    return s.trim().to_string();
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        panic!("{} was not written", f.display());
    }
    #[cfg(windows)]
    fn nothing_else_ran(base: &Path, dir: &Path) {
        let here = std::env::current_dir().unwrap();
        assert!(![base, dir, &here].iter().any(|d| d.join("pwned").exists()), "the folder's name ran as a command");
    }

    #[cfg(windows)]
    #[test]
    fn windows_vs_code_gets_the_folder_whatever_its_name() {
        let (base, dir) = awkward_folder();
        std::fs::write(base.join("code.cmd"), "@echo off\r\n>\"%~dp0got.txt\" echo(%1\r\n").unwrap();
        let native = dir.to_string_lossy().replace('/', "\\");
        assert!(vs_code(&[base.join("not here"), base.clone()], &native).unwrap());
        assert_eq!(wait_for(&base.join("got.txt")).trim_matches('"'), native);
        nothing_else_ran(&base, &dir);
        assert!(vs_code(&[], &native).is_err());
    }

    #[cfg(windows)]
    #[test]
    fn windows_terminal_gets_the_folder_and_the_command() {
        let (base, dir) = awkward_folder();
        let wt = base.join("wt stand-in.cmd");
        std::fs::write(&wt, "@echo off\r\n>\"%~dp0got.txt\" echo(%2\r\n").unwrap();
        windows_terminal(&wt.to_string_lossy(), &slash(&dir), None).unwrap();
        assert_eq!(wait_for(&base.join("got.txt")).trim_matches('"'), dir.to_string_lossy());
        nothing_else_ran(&base, &dir);
    }

    #[cfg(windows)]
    #[test]
    fn without_windows_terminal_an_agent_starts_in_a_console_in_the_folder() {
        let (base, dir) = awkward_folder();
        let bin = base.join("Program Files (x86)");
        std::fs::create_dir_all(&bin).unwrap();
        let agent = bin.join("claude.cmd");
        std::fs::write(&agent, "@echo off\r\n>\"%~dp0args.txt\" echo(%*\r\n>\"%~dp0cwd.txt\" cd\r\nexit\r\n").unwrap();
        // as agents::command_line writes it
        let line = format!("\"{}\" --resume abc-1", agent.display());
        windows_terminal("no-such-terminal.exe", &slash(&dir), Some(&line)).unwrap();
        assert_eq!(wait_for(&bin.join("args.txt")), "--resume abc-1");
        let cwd = wait_for(&bin.join("cwd.txt")); // its parents may be spelled as 8.3 short names
        assert!(cwd.ends_with(r"\a&mkdir pwned & 100% (b)"), "{cwd}");
        nothing_else_ran(&base, &dir);
    }

    #[test]
    fn slash_keeps_unix_paths_and_is_idempotent() {
        assert_eq!(slash(Path::new("/a/b c/d")), "/a/b c/d");
        assert_eq!(slash(Path::new(&slash(Path::new("/x/y")))), "/x/y");
    }

    #[test]
    fn long_windows_paths_are_shown_the_usual_way() {
        assert_eq!(plain(r"\\?\F:\Development\app"), r"F:\Development\app");
        assert_eq!(plain("//?/F:/Development/app"), "F:/Development/app");
        assert_eq!(plain(r"\\?\UNC\server\share\app"), r"\\server\share\app");
        assert_eq!(plain("//?/UNC/server/share"), "//server/share");
        assert_eq!(plain("/code/app"), "/code/app");
    }

    #[cfg(windows)]
    #[test]
    fn slash_turns_backslashes_forward_on_windows() {
        assert_eq!(slash(Path::new(r"C:\Users\me\code")), "C:/Users/me/code");
    }

    #[cfg(unix)]
    #[test]
    fn the_users_shell_tells_its_path() {
        use std::os::unix::fs::PermissionsExt;
        let dir = crate::profiles::testutil::home();
        let shell = |name: &str, body: &str| {
            let f = dir.join(name);
            std::fs::write(&f, format!("#!/bin/sh\n{body}\n")).unwrap();
            std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o755)).unwrap();
            f.to_string_lossy().to_string()
        };
        // $4 is the command, after -i -l -c
        let noisy = shell("noisy", "echo 'Welcome! PATH=/wrong'\nexport PATH=/me/.nvm/bin:/usr/bin:/bin\n/bin/sh -c \"$4\"");
        let secs = std::time::Duration::from_secs;
        assert_eq!(ask_shell_path(&noisy, secs(10)).unwrap(), "/me/.nvm/bin:/usr/bin:/bin");
        let lingering = shell("lingering", "export PATH=/x:/usr/bin:/bin\nsleep 30 &\n/bin/sh -c \"$4\"");
        let t = std::time::Instant::now();
        assert_eq!(ask_shell_path(&lingering, secs(10)).unwrap(), "/x:/usr/bin:/bin");
        assert!(t.elapsed() < secs(5), "a background process doesn't hold it up");
        let stuck = shell("stuck", "exec sleep 30");
        assert_eq!(ask_shell_path(&stuck, std::time::Duration::from_millis(300)), None);
        assert_eq!(ask_shell_path("/no/such/shell", secs(1)), None);
    }

    #[test]
    fn the_shells_folders_come_first_and_none_twice() {
        let j = |v: &[&str]| std::env::join_paths(v).unwrap();
        let p = merged_path(Some(j(&["/me/nvm", "/usr/bin"])), Some(j(&["/usr/bin", "/bin"])));
        let dirs: Vec<PathBuf> = std::env::split_paths(&p).collect();
        assert_eq!((dirs[0].clone(), dirs[1].clone()), (PathBuf::from("/me/nvm"), PathBuf::from("/usr/bin")));
        assert_eq!(dirs.iter().filter(|d| **d == PathBuf::from("/usr/bin")).count(), 1);
        assert!(dirs.contains(&PathBuf::from("/bin")));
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

#[cfg(all(test, not(windows)))]
mod bundle_tests {
    #[test]
    fn a_folder_that_could_be_an_app_is_only_shown() {
        use super::may_be_bundle;
        let base = crate::profiles::testutil::home();
        std::fs::create_dir_all(base.join("plain/Contents")).unwrap();
        std::fs::create_dir_all(base.join("repo")).unwrap();
        for d in ["notes.app", "x.pkg", "site.example", "plain"] {
            assert!(may_be_bundle(&base.join(d)), "{d}");
        }
        for d in ["repo", ".dotfiles"] {
            assert!(!may_be_bundle(&base.join(d)), "{d}");
        }
    }
}
