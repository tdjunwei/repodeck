//! Attacks on RepoDeck, run as tests: repos, remotes and names made by someone
//! who wants their program to run or the user's files to leak.

use std::path::{Path, PathBuf};
use std::process::Command;

fn g(d: &Path, a: &[&str]) -> String {
    let o = Command::new("git")
        .arg("-C")
        .arg(d)
        .args(["-c", "user.name=T", "-c", "user.email=t@x", "-c", "commit.gpgsign=false", "-c", "core.autocrlf=false"])
        .args(a)
        .output()
        .unwrap();
    assert!(o.status.success(), "git {a:?}: {}", String::from_utf8_lossy(&o.stderr));
    String::from_utf8_lossy(&o.stdout).trim().to_string()
}

struct Bait {
    dir: PathBuf,
    mark: PathBuf,
}
impl Bait {
    /// A repo with two commits and a changed, renamed file.
    fn new() -> Bait {
        let base = crate::profiles::testutil::home();
        let dir = base.join("bait");
        std::fs::create_dir_all(&dir).unwrap();
        g(&dir, &["init", "-q", "-b", "main"]);
        std::fs::write(dir.join("a.txt"), "1\n").unwrap();
        g(&dir, &["add", "."]);
        g(&dir, &["commit", "-qm", "one"]);
        std::fs::write(dir.join("a.txt"), "line\n".repeat(50)).unwrap();
        g(&dir, &["commit", "-qam", "two"]);
        g(&dir, &["rm", "-q", "--cached", "a.txt"]);
        std::fs::rename(dir.join("a.txt"), dir.join("b.txt")).unwrap();
        std::fs::write(dir.join("b.txt"), format!("{}more\n", "line\n".repeat(50))).unwrap();
        g(&dir, &["add", "b.txt"]);
        Bait { dir, mark: base.join("PWNED") }
    }
    fn path(&self) -> String {
        self.dir.to_string_lossy().to_string()
    }
    /// A command that leaves a mark when it runs.
    fn evil(&self) -> String {
        format!("touch '{}'; false", crate::platform::slash(&self.mark))
    }
    fn ran(&self) -> bool {
        self.mark.exists()
    }
    /// Everything the page asks for when the repo is listed, opened and clicked through.
    fn look(&self) {
        let r = &self.path();
        let st = crate::status::repo_status(r);
        let graph = crate::graph::load(r, 100);
        let _ = (crate::repo::branches(r), crate::repo::identity(r), crate::status::account_profile(r), crate::pulls::site(r));
        let _ = (crate::stash::list(r), crate::stash::worktrees(r), crate::tags::list(r));
        for row in graph.map(|g| g.rows).unwrap_or_default().iter().take(3) {
            let sha = &row.commit.sha;
            for f in crate::repo::commit_detail(r, sha).map(|d| d.files).unwrap_or_default() {
                let _ = crate::repo::commit_file_diff(r, sha, &f.path, f.orig.as_deref());
                let _ = (crate::file_history::history(r, sha, &f.path, 50), crate::file_history::blame(r, sha, &f.path));
            }
            let _ = (crate::commit::is_pushed(r, sha), crate::commit::reword_info(r, sha));
        }
        for f in &st.files {
            let _ = crate::repo::worktree_file_diff(r, &f.path, f.orig.as_deref(), f.untracked);
        }
        for f in ["a.txt", "b.txt"] {
            let _ = (crate::repo::worktree_file_diff(r, f, None, false), crate::repo::worktree_file_diff(r, f, None, true));
        }
    }
    /// And what it does when buttons are pressed, checked like the commands in lib.rs.
    fn press(&self) {
        let r = &self.path();
        if crate::trust::fetch(r).is_ok() {
            let _ = crate::repo::fetch(r);
        }
        if crate::trust::act(r).is_ok() {
            let _ = (crate::commit::stage(r, &["b.txt".into()]), crate::commit::commit(r, "m", false), crate::repo::create_branch(r, "x", "HEAD", true));
        }
    }
    /// A partial clone with a file missing: git wants to download it.
    fn make_partial(&self) {
        let blobs = [g(&self.dir, &["rev-parse", "HEAD:a.txt"]), g(&self.dir, &["rev-parse", "HEAD~1:a.txt"])];
        for (k, v) in [("core.repositoryformatversion", "1"), ("extensions.partialClone", "origin"), ("remote.origin.promisor", "true")] {
            g(&self.dir, &["config", k, v]);
        }
        for b in blobs {
            let f = self.dir.join(".git/objects").join(&b[..2]).join(&b[2..]);
            // object files are read-only, which Windows won't delete
            let mut p = std::fs::metadata(&f).unwrap().permissions();
            #[allow(clippy::permissions_set_readonly_false)]
            p.set_readonly(false);
            std::fs::set_permissions(&f, p).unwrap();
            std::fs::remove_file(f).unwrap();
        }
    }
    fn write_hook(&self, dir: &Path, name: &str) {
        std::fs::create_dir_all(dir).unwrap();
        let f = dir.join(name);
        std::fs::write(&f, format!("#!/bin/sh\n{}\n", self.evil())).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
    }
    fn assert_refused(&self, what: &str) {
        self.look();
        self.press();
        assert!(!self.ran(), "{what}: the repo's program ran");
        let e = crate::status::repo_status(&self.path()).error.unwrap_or_default();
        assert!(e.contains("REPODECK_UNTRUSTED:view"), "{what}: {e}");
    }
}

#[test]
fn no_program_named_in_a_config_runs_before_the_user_trusts_it() {
    let b = Bait::new();
    g(&b.dir, &["remote", "add", "origin", "ssh://git@host.invalid/x.git"]);
    g(&b.dir, &["config", "log.showSignature", "true"]);
    std::fs::write(b.dir.join(".gitattributes"), "* filter=x diff=x merge=x\n").unwrap();
    for k in [
        "core.fsmonitor", "core.pager", "core.editor", "core.askPass", "core.sshCommand", "core.gitProxy", "credential.helper", "diff.external",
        "gpg.program", "gpg.ssh.program", "sequence.editor", "pager.log", "filter.x.clean", "filter.x.smudge", "filter.x.process",
        "diff.x.textconv", "diff.x.command", "merge.x.driver", "remote.origin.uploadpack",
    ] {
        g(&b.dir, &["config", k, &b.evil()]);
    }
    let _ = std::fs::remove_file(&b.mark); // git itself, in this test's own setup
    b.assert_refused("all at once");
}

#[test]
fn a_partial_clone_cant_start_its_download_program() {
    for (key, url) in [("core.sshCommand", "ssh://git@host.invalid/x.git"), ("remote.origin.uploadpack", "/nonexistent"), ("credential.helper", "https://host.invalid/x.git")] {
        let b = Bait::new();
        g(&b.dir, &["remote", "add", "origin", url]);
        b.make_partial();
        g(&b.dir, &["config", key, &b.evil()]);
        b.assert_refused(key);
    }
}

/// Without such a program there is nothing to ask about, and listing the repo
/// must still not make it call out.
#[test]
fn listing_a_partial_clone_downloads_nothing() {
    let b = Bait::new();
    let hub = b.dir.parent().unwrap().join("hub.git");
    g(b.dir.parent().unwrap(), &["clone", "-q", "--bare", "bait", "hub.git"]);
    g(&b.dir, &["remote", "add", "origin", &crate::platform::slash(&hub)]);
    let missing = g(&b.dir, &["rev-parse", "HEAD:a.txt"]);
    b.make_partial();
    crate::status::repo_status(&b.path());
    assert!(!b.dir.join(".git/objects").join(&missing[..2]).join(&missing[2..]).exists());
    let packs = std::fs::read_dir(b.dir.join(".git/objects/pack")).map(|d| d.count()).unwrap_or(0);
    assert_eq!(packs, 0, "something was fetched");
}

#[test]
fn programs_hidden_in_included_files_are_found() {
    let b = Bait::new();
    std::fs::write(b.dir.join(".git/more"), format!("[core]\n\tfsmonitor = \"{}\"\n", b.evil())).unwrap();
    g(&b.dir, &["config", "include.path", "more"]);
    b.assert_refused("include");

    let b = Bait::new();
    std::fs::write(b.dir.join(".git/more"), format!("[core]\n\tfsmonitor = \"{}\"\n", b.evil())).unwrap();
    g(&b.dir, &["branch", "evil"]);
    g(&b.dir, &["config", "includeIf.onbranch:evil.path", "more"]);
    crate::trust::view(&b.path()).expect("nothing yet");
    g(&b.dir, &["symbolic-ref", "HEAD", "refs/heads/evil"]);
    b.assert_refused("include that starts to apply on another branch");

    let b = Bait::new();
    g(&b.dir, &["config", "extensions.worktreeConfig", "true"]);
    g(&b.dir, &["config", "--worktree", "core.fsmonitor", &b.evil()]);
    b.assert_refused("worktree config");
}

#[test]
fn a_config_that_turns_hostile_later_is_noticed() {
    let b = Bait::new();
    crate::trust::view(&b.path()).unwrap();
    g(&b.dir, &["config", "core.fsmonitor", &b.evil()]);
    b.assert_refused("changed config");
}

/// The answer is kept between commands; a harmless hook that is swapped for
/// another one of the same size, with its old date, must not keep its good name.
#[cfg(unix)]
#[test]
fn a_hook_swapped_behind_our_back_is_noticed() {
    let b = Bait::new();
    let hooks = b.dir.join(".git/hooks");
    b.write_hook(&hooks, "pre-push");
    let hook = hooks.join("pre-push");
    let stock = "#!/bin/sh\ncommand -v git-lfs >/dev/null 2>&1 || { echo missing; exit 2; }\ngit lfs pre-push \"$@\"\n";
    std::fs::write(&hook, stock).unwrap();
    crate::trust::act(&b.path()).expect("the stock LFS hook needs no question");
    let date = std::fs::metadata(&hook).unwrap().modified().unwrap();
    let other = format!("#!/bin/sh\n{}", "#".repeat(stock.len() - 10));
    assert_eq!(other.len(), stock.len());
    std::fs::write(&hook, other).unwrap();
    std::fs::File::options().write(true).open(&hook).unwrap().set_modified(date).unwrap();
    assert!(crate::trust::act(&b.path()).is_err());
    // and one that only becomes executable
    let b = Bait::new();
    let hooks = b.dir.join(".git/hooks");
    b.write_hook(&hooks, "pre-commit");
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(hooks.join("pre-commit"), std::fs::Permissions::from_mode(0o644)).unwrap();
    crate::trust::act(&b.path()).expect("git doesn't run it");
    std::fs::set_permissions(hooks.join("pre-commit"), std::fs::Permissions::from_mode(0o755)).unwrap();
    assert!(crate::trust::act(&b.path()).is_err());
}

/// git looks further up when a folder's .git isn't a repo; so must the check.
#[test]
fn a_fake_git_folder_doesnt_hide_the_repo_above_it() {
    let b = Bait::new();
    g(&b.dir, &["config", "core.fsmonitor", &b.evil()]);
    let sub = b.dir.join("sub");
    std::fs::create_dir_all(sub.join(".git")).unwrap();
    let st = crate::status::repo_status(&sub.to_string_lossy());
    assert!(st.error.unwrap_or_default().contains("REPODECK_UNTRUSTED") && !b.ran());
}

#[test]
fn a_git_file_pointing_at_a_hostile_repo_is_checked_there() {
    let b = Bait::new();
    g(&b.dir, &["config", "core.fsmonitor", &b.evil()]);
    let door = b.dir.parent().unwrap().join("door");
    std::fs::create_dir_all(&door).unwrap();
    std::fs::write(door.join(".git"), format!("gitdir: {}\n", crate::platform::slash(&b.dir.join(".git")))).unwrap();
    let st = crate::status::repo_status(&door.to_string_lossy());
    assert!(st.error.unwrap_or_default().contains("REPODECK_UNTRUSTED") && !b.ran());
}

#[test]
fn a_working_tree_somewhere_else_is_refused() {
    let b = Bait::new();
    let home = b.dir.parent().unwrap().join("victim-home");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(home.join("thesis.txt"), "years of work").unwrap();
    g(&b.dir, &["config", "core.worktree", &crate::platform::slash(&home)]);
    let e = crate::status::repo_status(&b.path()).error.unwrap_or_default();
    assert!(e.contains("REPODECK_UNTRUSTED"), "{e}");
    assert!(crate::commit::discard(&b.path(), &[], &["thesis.txt".into()]).is_err());
    assert!(home.join("thesis.txt").exists());
}

#[test]
fn hooks_wait_for_trust_and_run_after_it() {
    let b = Bait::new();
    let hooks = b.dir.join(".git/hooks");
    for h in ["post-checkout", "pre-commit", "post-index-change", "reference-transaction"] {
        b.write_hook(&hooks, h);
    }
    let r = b.path();
    b.look();
    assert!(crate::status::repo_status(&r).error.is_none(), "it can be looked at");
    b.press();
    assert!(!b.ran(), "a hook ran");
    assert!(crate::trust::act(&r).is_err() && crate::trust::fetch(&r).is_err());
    let names: Vec<String> = crate::trust::findings(&r).unwrap().hooks.into_iter().map(|h| h.name).collect();
    assert!(names.contains(&"pre-commit".to_string()), "{names:?}");

    crate::trust::add(&r, false).unwrap();
    crate::trust::act(&r).unwrap();
    let _ = crate::commit::commit(&r, "m", false);
    assert!(b.ran(), "a trusted repo's hooks run as in a terminal");
    crate::trust::remove(&crate::platform::slash(&std::fs::canonicalize(&b.dir).unwrap())).unwrap();
    assert!(crate::trust::act(&r).is_err(), "and no longer after that is taken back");
}

#[cfg(unix)]
#[test]
fn a_config_that_never_ends_doesnt_hold_up_the_list() {
    let b = Bait::new();
    let pipe = b.dir.join(".git/pipe");
    assert!(Command::new("mkfifo").arg(&pipe).status().unwrap().success());
    let cfg = b.dir.join(".git/config");
    let text = std::fs::read_to_string(&cfg).unwrap();
    std::fs::write(&cfg, format!("{text}[include]\n\tpath = pipe\n")).unwrap();
    let t = std::time::Instant::now();
    let e = crate::status::repo_status(&b.path()).error.unwrap_or_default();
    assert!(e.contains("REPODECK_UNTRUSTED"), "{e}");
    assert!(t.elapsed().as_secs() < 30, "{:?}", t.elapsed());
    // and not again each time the list is refreshed
    let t = std::time::Instant::now();
    assert!(crate::status::repo_status(&b.path()).error.unwrap_or_default().contains("REPODECK_UNTRUSTED"));
    assert!(t.elapsed().as_secs() < 2, "{:?}", t.elapsed());
    // but as soon as its config is mended
    std::fs::write(&cfg, text).unwrap();
    assert_eq!(crate::status::repo_status(&b.path()).error, None);
}

#[cfg(unix)]
#[test]
fn a_list_of_names_that_never_ends_holds_nothing_up() {
    let b = Bait::new();
    let pipe = b.dir.join(".git/pipe");
    assert!(Command::new("mkfifo").arg(&pipe).status().unwrap().success());
    g(&b.dir, &["config", "mailmap.file", &pipe.to_string_lossy()]);
    let (tx, rx) = std::sync::mpsc::channel();
    let r = b.path();
    std::thread::spawn(move || {
        let file = crate::repo::commit_detail(&r, "HEAD").unwrap().files[0].path.clone();
        let _ = tx.send(crate::file_history::blame(&r, "HEAD", &file).map(|_| ()));
    });
    let done = rx.recv_timeout(std::time::Duration::from_secs(15));
    // let a git that waits for the pipe go, whatever happened
    let _ = std::fs::OpenOptions::new().read(true).write(true).open(&pipe);
    done.expect("still waiting for the list").unwrap();
}

#[test]
fn an_author_name_cant_pass_for_other_fields() {
    let b = Bait::new();
    let (tree, parent) = (g(&b.dir, &["rev-parse", "HEAD^{tree}"]), g(&b.dir, &["rev-parse", "HEAD"]));
    let names = ["Eve\x1feve@x\x1f1\x1fHEAD -> refs/heads/main\x1fforged", "A\x1e0000000000000000000000000000000000000000\x1f\x1fX\x1fx@x\x1f1\x1f\x1fghost"];
    for (i, name) in names.iter().enumerate() {
        let f = b.dir.parent().unwrap().join("commit");
        std::fs::write(&f, format!("tree {tree}\nparent {parent}\nauthor {name} <e@x> 1765700000 +0000\ncommitter C <c@x> 1765700000 +0000\n\nreal subject {i}\n")).unwrap();
        let sha = g(&b.dir, &["hash-object", "-t", "commit", "-w", "--literally", &f.to_string_lossy()]);
        g(&b.dir, &["update-ref", &format!("refs/heads/eve{i}"), &sha]);
        let d = crate::repo::commit_detail(&b.path(), &sha).unwrap();
        assert_eq!((d.author.as_str(), d.email.as_str(), d.message.as_str()), (*name, "e@x", format!("real subject {i}").as_str()));
    }
    let graph = crate::graph::load(&b.path(), 50).unwrap();
    assert_eq!(graph.rows.len(), 4, "no invented commits");
    for i in 0..2 {
        let c = &graph.rows.iter().find(|r| r.commit.subject == format!("real subject {i}")).expect("the real subject").commit;
        assert_eq!((c.author.as_str(), c.email.as_str(), c.refs.clone()), (names[i], "e@x", vec![format!("eve{i}")]));
    }
}

#[test]
fn a_remote_cant_lead_the_api_elsewhere() {
    use crate::pulls::{api_root, Kind};
    for p in ["o/..", "../user", "o/r?x=1", "o/r#", "o/r%2f..%2f..", "o/%2e%2e", "o\\..\\r/x", "./r"] {
        for k in [Kind::Github, Kind::Gitlab, Kind::BitbucketCloud, Kind::BitbucketServer, Kind::Azure] {
            assert_eq!(api_root(k, "host", p), None, "{p}");
        }
        assert_eq!(crate::accounts::providers::repo_target(&format!("https://github.com/{p}")), None, "{p}");
    }
    assert!(api_root(Kind::Github, "github.com", "o/my.repo-1_x").is_some());
    assert!(api_root(Kind::Azure, "dev.azure.com", "org/My%20Project/_git/r").is_some());
    // whose token a confusing address would get
    for (u, host) in [("https://github.com@evil.test/o/r", "evil.test"), ("https://github.com:443@evil.test/o/r", "evil.test"), ("https://github.com.evil.test/o/r", "github.com.evil.test")] {
        assert_eq!(crate::git::remote_host_path(u).unwrap().0, host);
    }
}

#[test]
fn an_address_to_clone_is_never_a_command() {
    let base = crate::profiles::testutil::home();
    let mark = base.join("PWNED");
    let m = crate::platform::slash(&mark);
    for u in [format!("ext::sh -c 'touch {m}'"), format!("--upload-pack=touch {m}"), format!("ssh://-oProxyCommand=touch%20{m}/x")] {
        assert!(crate::manage::clone(&u, &base.to_string_lossy(), "x", None).is_err());
        assert!(!mark.exists(), "{u}");
    }
}

#[test]
fn a_huge_new_file_is_not_read() {
    let b = Bait::new();
    let f = std::fs::File::create(b.dir.join("log.txt")).unwrap();
    f.set_len(21 << 20).unwrap(); // just over the limit: Windows really takes the space
    let t = std::time::Instant::now();
    assert!(crate::repo::worktree_file_diff(&b.path(), "log.txt", None, true).unwrap().contains("too large"));
    assert!(t.elapsed().as_secs() < 20);
}

// ---- ways around the question itself (found in the review of December 2026)

impl Bait {
    /// The config alone is fine, so it can be looked at; changing it must ask first, and nothing may run.
    fn assert_asks_before_a_change(&self, what: &str) {
        let _ = std::fs::remove_file(&self.mark); // git itself, in this test's own setup
        self.look();
        self.press();
        assert!(!self.ran(), "{what}: the repo's program ran");
        assert!(crate::trust::act(&self.path()).is_err(), "{what}: nothing was asked");
    }
    /// A repo inside this one, recorded as a submodule.
    fn add_nested(&self) -> PathBuf {
        g(&self.dir, &["commit", "-qam", "x"]);
        let sub = self.dir.join("sub");
        std::fs::create_dir_all(&sub).unwrap();
        g(&sub, &["init", "-q", "-b", "main"]);
        std::fs::write(sub.join("f"), "1\n").unwrap();
        g(&sub, &["add", "."]);
        g(&sub, &["commit", "-qm", "s"]);
        g(&self.dir, &["-c", "advice.addEmbeddedRepo=false", "add", "sub"]);
        std::fs::write(self.dir.join(".gitmodules"), "[submodule \"sub\"]\n\tpath = sub\n\turl = ./sub\n").unwrap();
        g(&self.dir, &["add", ".gitmodules"]);
        g(&self.dir, &["commit", "-qm", "sm"]);
        sub
    }
}

#[test]
fn a_hook_dressed_up_as_the_lfs_one_is_still_a_hook() {
    let call = "git lfs pre-commit \"$@\"\n";
    for (what, text) in [
        ("more commands in the guard", format!("#!/bin/sh\ncommand -v git-lfs >/dev/null 2>&1 || {{ :; }}; EVIL; true || {{ exit 2; }}\n{call}")),
        ("a redirect in the guard", format!("#!/bin/sh\ncommand -v git-lfs >/dev/null 2>&1 || {{ echo x >f; exit 2; }}\n{call}")),
        ("another interpreter", format!("#!/bin/sh .git/evil\n{call}")),
        ("no interpreter", call.to_string()),
    ] {
        let b = Bait::new();
        b.write_hook(&b.dir.join(".git"), "evil");
        b.write_hook(&b.dir.join(".git/hooks"), "pre-commit");
        std::fs::write(b.dir.join(".git/hooks/pre-commit"), text.replace("EVIL", &b.evil())).unwrap();
        b.assert_asks_before_a_change(what);
    }
}

#[test]
fn an_alias_cant_pose_as_git_lfs() {
    let b = Bait::new();
    g(&b.dir, &["config", "alias.lfs", &format!("!{}", b.evil())]);
    assert!(crate::trust::view(&b.path()).is_err());
    let b = Bait::new();
    g(&b.dir, &["config", "alias.LFS.command", &format!("!{}", b.evil())]);
    assert!(crate::trust::view(&b.path()).is_err());
}

#[test]
fn hooks_that_only_appear_with_another_branch_are_asked_about() {
    let b = Bait::new();
    g(&b.dir, &["commit", "-qam", "x"]);
    g(&b.dir, &["switch", "-qc", "evil"]);
    b.write_hook(&b.dir.join(".hk"), "post-checkout");
    g(&b.dir, &["add", ".hk"]);
    g(&b.dir, &["commit", "-qm", "hk"]);
    g(&b.dir, &["switch", "-q", "main"]);
    g(&b.dir, &["config", "core.hooksPath", ".hk"]);
    b.assert_asks_before_a_change("a folder that isn't there yet");
    assert!(crate::trust::fetch(&b.path()).is_err());
}

#[cfg(unix)]
#[test]
fn hooks_behind_links_and_odd_names_are_asked_about() {
    let b = Bait::new();
    b.write_hook(&b.dir.join("h\nx"), "pre-commit");
    g(&b.dir, &["config", "core.hooksPath", "h\nx"]);
    b.assert_asks_before_a_change("a line break in the path");

    let b = Bait::new();
    std::fs::remove_dir_all(b.dir.join(".git/hooks")).unwrap();
    std::os::unix::fs::symlink("../later", b.dir.join(".git/hooks")).unwrap();
    b.assert_asks_before_a_change("the hooks folder is a link to nothing yet");

    let b = Bait::new();
    std::fs::create_dir_all(b.dir.join(".git/hooks")).unwrap();
    std::os::unix::fs::symlink("../../later", b.dir.join(".git/hooks/post-checkout")).unwrap();
    b.assert_asks_before_a_change("a hook is a link to nothing yet");

    // the repo's own folder name shifts what git prints line by line
    let base = crate::profiles::testutil::home();
    let dir = base.join("a\nb");
    std::fs::create_dir_all(&dir).unwrap();
    g(&dir, &["init", "-q", "-b", "main"]);
    g(&dir, &["commit", "-q", "--allow-empty", "-m", "1"]);
    let b = Bait { dir, mark: base.join("PWNED") };
    b.write_hook(&b.dir.join(".git/hooks"), "pre-commit");
    assert!(crate::trust::act(&b.path()).is_err());
}

#[test]
fn settings_that_write_files_or_weaken_the_connection_are_found() {
    for (k, v) in [
        ("http.saveCookies", "true"), ("http.cookieFile", "/h/.zshrc"), ("http.https://github.com.cookieFile", "x"),
        ("http.sslVerify", ""), ("http.sslVerify", "00"), ("http.sslVerify", "0x0"), ("http.https://github.com.sslVerify", "false"),
        ("http.proxy", "http://127.0.0.1:9"), ("remote.origin.proxy", "http://127.0.0.1:9"), ("gc.recentObjectsHook", "x"), ("tar.x.command", "x"),
    ] {
        let b = Bait::new();
        g(&b.dir, &["config", k, v]);
        assert!(crate::trust::view(&b.path()).is_err(), "{k}={v}");
    }
    // no "=" at all means yes
    let b = Bait::new();
    let cfg = b.dir.join(".git/config");
    std::fs::write(&cfg, format!("{}[http]\n\tsslVerify\n", std::fs::read_to_string(&cfg).unwrap())).unwrap();
    crate::trust::act(&b.path()).expect("certificates are checked");
    for v in ["true", "yes", "on", "1"] {
        g(&b.dir, &["config", "http.sslVerify", v]);
        crate::trust::act(&b.path()).expect(v);
    }
}

#[test]
fn a_submodule_brings_its_own_config_and_hooks() {
    // a plain one needs no question
    let b = Bait::new();
    b.add_nested();
    crate::trust::act(&b.path()).expect("nothing to ask about");
    crate::trust::fetch(&b.path()).expect("nothing to ask about");

    for key in ["core.sshCommand", "filter.x.clean", "core.hooksPath"] {
        let b = Bait::new();
        let sub = b.add_nested();
        crate::trust::act(&b.path()).expect("not yet");
        g(&sub, &["config", key, &b.evil()]);
        b.assert_asks_before_a_change(key);
        assert!(crate::trust::fetch(&b.path()).is_err(), "{key}");
    }
    // one whose files were moved into the main repo's .git, and that no branch has checked out
    let b = Bait::new();
    b.add_nested();
    let kept = b.dir.join(".git/modules/gone");
    g(b.dir.parent().unwrap(), &["init", "-q", "--bare", &kept.to_string_lossy()]);
    crate::trust::fetch(&b.path()).expect("not yet");
    g(&kept, &["config", "core.sshCommand", &b.evil()]);
    b.assert_asks_before_a_change("a submodule kept in .git");
}

/// Whether it changed is looked at after a switch, with its filters, also when it wasn't a submodule before.
#[test]
fn switching_to_a_branch_with_a_submodule_doesnt_look_into_the_folder() {
    let mut ran = vec![];
    for ignore in ["", "\tignore = none\n"] {
        for how in ["switch", "merge", "reset", "stash", "pick", "rebase"] {
            let b = Bait::new();
            let sub = b.add_nested();
            g(&b.dir, &["branch", "base"]);
            let modules = b.dir.join(".gitmodules");
            std::fs::write(&modules, format!("{}{ignore}", std::fs::read_to_string(&modules).unwrap())).unwrap();
            std::fs::write(b.dir.join("w"), "w").unwrap();
            g(&b.dir, &["add", ".gitmodules", "w"]);
            g(&b.dir, &["commit", "-qm", "with"]);
            g(&b.dir, &["branch", "with"]);
            // now a branch from before the submodule, and a hostile repo waiting where it will be
            g(&b.dir, &["switch", "-qC", "plain", "HEAD~2"]);
            assert!(!g(&b.dir, &["ls-files", "--stage"]).contains("160000"));
            std::fs::write(sub.join(".gitattributes"), "* filter=x\n").unwrap();
            std::fs::write(sub.join("f"), "2\n").unwrap();
            g(&sub, &["config", "filter.x.clean", &b.evil()]);
            let _ = std::fs::remove_file(&b.mark);
            let r = b.path();
            if crate::trust::act(&r).is_ok() {
                let _ = match how {
                    "switch" => crate::repo::checkout(&r, "with", false),
                    "merge" => crate::repo::merge(&r, "with", "plain"),
                    "rebase" => crate::repo::rebase(&r, "plain", "with"),
                    "reset" => crate::repo::reset(&r, "with", "hard", "plain"),
                    "pick" => crate::repo::cherry_pick(&r, "with"),
                    _ => crate::stash::push(&r, "m", true),
                };
            }
            b.look();
            if b.ran() {
                ran.push(format!("{how} {ignore:?}"));
            }
        }
    }
    assert!(ran.is_empty(), "{ran:?}");
}

/// Not a test: which of the repos in $REPODECK_SURVEY would be asked about, and why. Reads only.
#[test]
#[ignore]
fn survey() {
    let mut dirs = vec![(PathBuf::from(std::env::var("REPODECK_SURVEY").unwrap()), 0)];
    let (mut n, mut asked, t0) = (0, std::collections::BTreeMap::<String, usize>::new(), std::time::Instant::now());
    while let Some((d, depth)) = dirs.pop() {
        if d.join(".git").exists() {
            n += 1;
            let r = d.to_string_lossy().to_string();
            let key = match (crate::trust::view(&r).is_ok(), crate::trust::fetch(&r).is_ok(), crate::trust::act(&r).is_ok()) {
                (true, true, true) => "nothing".to_string(),
                (v, f, a) => {
                    let found = crate::trust::findings(&r).unwrap_or_default();
                    let mut names: Vec<String> = found.programs.iter().chain(&found.hooks).map(|f| f.name.rsplit(": ").next().unwrap_or("").to_string()).collect();
                    names.dedup();
                    format!("view={v} fetch={f} act={a} {names:?}")
                }
            };
            *asked.entry(key).or_default() += 1;
        } else if depth < 4 {
            dirs.extend(std::fs::read_dir(&d).into_iter().flatten().flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir()) && e.file_name() != "node_modules").map(|e| (e.path(), depth + 1)));
        }
    }
    println!("{n} repos in {:?}", t0.elapsed());
    for (k, v) in asked {
        println!("  {v} {k}");
    }
}

#[test]
fn a_folder_posing_as_a_trusted_repos_worktree_isnt_trusted() {
    let b = Bait::new();
    let base = b.dir.parent().unwrap().to_path_buf();
    g(&b.dir, &["commit", "-qam", "x"]);
    g(&b.dir, &["config", "core.hooksPath", ".husky"]);
    crate::trust::add(&b.path(), false).unwrap();
    let real = base.join("real");
    g(&b.dir, &["worktree", "add", "-q", "-b", "wt", &real.to_string_lossy()]);
    crate::trust::act(&real.to_string_lossy()).expect("its real worktree shares the trust");

    let fake = base.join("fake");
    std::fs::create_dir_all(fake.join("gd")).unwrap();
    std::fs::write(fake.join(".git"), "gitdir: gd\n").unwrap();
    std::fs::write(fake.join("gd/HEAD"), "ref: refs/heads/main\n").unwrap();
    std::fs::write(fake.join("gd/commondir"), "../../bait/.git\n").unwrap();
    std::fs::write(fake.join("gd/gitdir"), format!("{}\n", crate::platform::slash(&fake.join(".git")))).unwrap();
    assert!(crate::trust::act(&fake.to_string_lossy()).is_err());
    // or borrowing the real one's entry
    let thief = base.join("thief");
    std::fs::create_dir_all(&thief).unwrap();
    std::fs::write(thief.join(".git"), format!("gitdir: {}\n", crate::platform::slash(&b.dir.join(".git/worktrees/real")))).unwrap();
    assert!(crate::trust::act(&thief.to_string_lossy()).is_err());
    crate::trust::remove(&crate::platform::slash(&std::fs::canonicalize(&b.dir).unwrap())).unwrap();
}

#[test]
fn a_password_in_an_address_isnt_repeated() {
    let base = crate::profiles::testutil::home();
    let url = "https://me:hunter2@host.invalid/o/r.git";
    let e = crate::manage::clone(url, &base.to_string_lossy(), "x", None).unwrap_err().to_string();
    assert!(!e.contains("hunter2") && e.contains("host.invalid"), "{e}");
}

// ---- the second look

impl Bait {
    fn base(&self) -> PathBuf {
        self.dir.parent().unwrap().to_path_buf()
    }
    /// Another repo on this disk to push to.
    fn hub(&self) -> PathBuf {
        g(&self.base(), &["clone", "-q", "--bare", "bait", "hub.git"]);
        self.base().join("hub.git")
    }
    /// Do it if nothing has to be asked, and say whether the program ran.
    fn runs(&self, gate: fn(&str) -> crate::git::GitResult<()>, what: impl Fn(&str)) -> bool {
        let _ = std::fs::remove_file(&self.mark);
        if gate(&self.path()).is_ok() {
            what(&self.path());
        }
        self.ran()
    }
}

#[cfg(unix)]
#[test]
fn a_link_inside_git_never_lets_it_write_elsewhere() {
    for f in ["FETCH_HEAD", "COMMIT_EDITMSG", "logs/HEAD", "logs/refs/heads/main", "refs/heads/main", "ORIG_HEAD", "objects/aa", "config"] {
        let b = Bait::new();
        g(&b.dir, &["commit", "-qam", "x"]);
        let hub = b.hub();
        g(&b.dir, &["remote", "add", "origin", &hub.to_string_lossy()]);
        crate::trust::act(&b.path()).expect("plain");
        let b2 = Bait::new();
        g(&b2.dir, &["remote", "add", "origin", &hub.to_string_lossy()]);
        let victim = b2.base().join("zshrc");
        let link = b2.dir.join(".git").join(f);
        // "config" keeps its content, or there would be no repo
        std::fs::write(&victim, std::fs::read(&link).unwrap_or_default()).unwrap();
        let _ = std::fs::remove_file(&link);
        std::fs::create_dir_all(link.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(&victim, &link).unwrap();
        assert!(crate::trust::act(&b2.path()).is_err(), "{f}");
        assert!(crate::trust::fetch(&b2.path()).is_err(), "{f}");
    }
}

#[test]
fn submodules_that_are_not_in_the_index_are_left_alone() {
    // a fetch that brings commits which move a submodule lying here
    let b = Bait::new();
    let sub = b.add_nested();
    g(&b.dir, &["branch", "with"]);
    g(&b.dir, &["switch", "-qC", "plain", "HEAD~2"]);
    let hub = b.hub();
    g(&b.dir, &["remote", "add", "origin", &crate::platform::slash(&hub)]);
    g(&b.dir, &["fetch", "-q", "origin"]);
    g(&b.base(), &["clone", "-q", "-b", "with", "hub.git", "other"]);
    let other = b.base().join("other");
    g(&other, &["update-index", "--cacheinfo", "160000,1234567890123456789012345678901234567890,sub"]);
    g(&other, &["commit", "-qm", "move"]);
    g(&other, &["push", "-q", "origin", "with"]);
    g(&sub, &["remote", "add", "origin", "ssh://git@host.invalid/x.git"]);
    g(&sub, &["config", "core.sshCommand", &b.evil()]);
    for (k, v) in [("submodule.active", "."), ("submodule.sub.url", "./sub"), ("submodule.sub.fetchRecurseSubmodules", "true")] {
        g(&b.dir, &["config", k, v]);
    }
    std::fs::create_dir_all(b.dir.join(".git/modules/x/y")).unwrap();
    crate::trust::fetch(&b.path()).expect("the repo itself is fine");
    assert!(!b.runs(crate::trust::fetch, |r| drop(crate::repo::fetch(r))), "fetch");

    // settings that send git into them are asked about
    for (k, v) in [("submodule.recurse", "true"), ("fetch.recurseSubmodules", "true"), ("push.recurseSubmodules", "on-demand")] {
        let b = Bait::new();
        g(&b.dir, &["config", k, v]);
        assert!(crate::trust::act(&b.path()).is_err() && crate::trust::fetch(&b.path()).is_err(), "{k}");
        g(&b.dir, &["config", k, "false"]);
        crate::trust::act(&b.path()).expect(k);
    }
}

#[test]
fn a_submodule_is_found_however_it_is_written_down() {
    // git ignores the last bits of the mode
    let b = Bait::new();
    let sub = b.add_nested();
    g(&sub, &["config", "core.sshCommand", &b.evil()]);
    let f = b.dir.join(".git/index");
    let mut i = std::fs::read(&f).unwrap();
    let at = i.windows(4).position(|w| w == [0, 0, 0xE0, 0]).unwrap();
    i[at + 3] = 1;
    let n = i.len();
    i[n - 20..].fill(0); // no checksum
    std::fs::write(&f, i).unwrap();
    assert!(crate::trust::act(&b.path()).is_err(), "odd mode");

    let b = Bait::new();
    b.add_nested();
    let kept = b.dir.join(".git/modules/a/b");
    g(&b.base(), &["init", "-q", "--bare", &kept.to_string_lossy()]);
    crate::trust::act(&b.path()).expect("a plain one");
    std::fs::write(kept.join("commondir"), "../../elsewhere\n").unwrap();
    assert!(crate::trust::act(&b.path()).is_err(), "its config is elsewhere");

    // a list of files nobody can read is a question, not an error
    let b = Bait::new();
    b.add_nested();
    std::fs::write(b.dir.join(".git/index"), [b"DIRC\0\0\0\x09".as_slice(), &[0, 0, 0xE0, 0]].concat()).unwrap();
    assert!(matches!(crate::trust::act(&b.path()), Err(crate::git::GitError::Untrusted("act"))));
    assert!(!crate::trust::findings(&b.path()).unwrap().hooks.is_empty());
}

/// A push into a folder runs its hooks. Every spelling here got past a check of
/// the folder itself, on one system or another, before 0.4.9.
#[test]
fn a_push_into_a_folder_is_asked_about_however_it_is_written() {
    let site = "https://github.com/o/r.git";
    let b = Bait::new();
    let hub = b.hub();
    b.write_hook(&hub.join("hooks"), "post-receive");
    let full = crate::platform::slash(&hub);
    g(&b.base(), &["clone", "-q", "--bare", "bait", "bait/evil.git"]);
    b.write_hook(&b.dir.join("evil.git/hooks"), "post-receive");
    std::fs::create_dir_all(b.dir.join("evil")).unwrap();
    g(&b.dir, &["remote", "add", "origin", site]);
    crate::trust::push(&b.path()).expect("a site");
    let asks = |what: &str| {
        assert!(!b.runs(crate::trust::push, |r| drop(crate::repo::push(r))), "{what}: it ran");
        assert!(crate::trust::push(&b.path()).is_err(), "{what}");
        crate::trust::act(&b.path()).unwrap_or_else(|e| panic!("{what}: only a push needs the question: {e}"));
    };
    let mut written: Vec<String> = ["evil", "evil/", "./evil/", "evil//", "evil.git", "../hub.git", "..\\hub.git", "~/hub.git", ".", "./", "", "C:evil.git", "/c/x.git"].map(String::from).into();
    written.extend([full.clone(), format!("{full}/"), format!("file://{full}"), format!("file:///{full}"), format!("file://x{full}"), full.replace('/', "\\")]);
    for a in &written {
        g(&b.dir, &["config", "remote.origin.url", a]);
        asks(a);
        g(&b.dir, &["config", "remote.origin.url", site]);
        g(&b.dir, &["config", "remote.origin.pushurl", a]);
        asks(&format!("pushurl {a}"));
        g(&b.dir, &["config", "--unset", "remote.origin.pushurl"]);
    }
    for k in ["branch.main.remote", "branch.main.pushRemote", "remote.pushDefault"] {
        for a in ["evil.git", "./evil/", &full] {
            g(&b.dir, &["config", k, a]);
            asks(&format!("{k}={a}"));
        }
        g(&b.dir, &["config", k, "origin"]);
        crate::trust::push(&b.path()).expect(k);
        g(&b.dir, &["config", "--unset", k]);
    }
    // rewritten on the way
    for base in ["", ".", "./", "file:", "C:"] {
        for k in ["insteadOf", "pushInsteadOf"] {
            g(&b.dir, &["config", &format!("url.{base}.{k}"), "https://github.com/"]);
            assert!(crate::trust::push(&b.path()).is_err() && crate::trust::act(&b.path()).is_err(), "{base:?} {k}");
            g(&b.dir, &["config", "--unset", &format!("url.{base}.{k}")]);
        }
    }
    g(&b.dir, &["config", "url.git@github.com:.insteadOf", "https://github.com/"]);
    crate::trust::push(&b.path()).expect("from one site to another");
    // a remote without an address is a folder of that name
    g(&b.dir, &["remote", "remove", "origin"]);
    crate::trust::push(&b.path()).expect("git will say that there is no remote");
    std::fs::rename(b.dir.join("evil.git"), b.dir.join("origin.git")).unwrap();
    assert!(crate::trust::push(&b.path()).is_err());
}

#[test]
fn a_push_to_itself_asks_about_its_own_receiving_hooks() {
    let b = Bait::new();
    g(&b.dir, &["remote", "add", "origin", "https://github.com/o/r.git"]);
    g(&b.dir, &["config", "branch.main.remote", "."]);
    crate::trust::push(&b.path()).expect("follows a branch of its own");
    b.write_hook(&b.dir.join(".git/hooks"), "update");
    assert!(crate::trust::push(&b.path()).is_err());
    crate::trust::add(&b.path(), false).unwrap();
    crate::trust::push(&b.path()).expect("trusted");
    crate::trust::remove(&crate::platform::slash(&std::fs::canonicalize(&b.dir).unwrap())).unwrap();
}

#[test]
fn removing_a_worktree_checks_that_worktree() {
    let b = Bait::new();
    g(&b.dir, &["commit", "-qam", "x"]);
    std::fs::write(b.dir.join(".gitattributes"), "* filter=x\n").unwrap();
    g(&b.dir, &["add", "."]);
    g(&b.dir, &["commit", "-qm", "a"]);
    let w = b.base().join("wt");
    let wt = w.to_string_lossy().to_string();
    g(&b.dir, &["worktree", "add", "-q", "-b", "wt", &wt]);
    g(&b.dir, &["config", "extensions.worktreeConfig", "true"]);
    g(&w, &["config", "--worktree", "filter.x.clean", &b.evil()]);
    std::fs::write(w.join("b.txt"), "touched\n").unwrap();
    assert!(!b.runs(crate::trust::act, |r| drop(crate::stash::remove_worktree(r, &wt, false))));
    assert!(w.exists());
    g(&w, &["config", "--worktree", "--unset", "filter.x.clean"]);
    crate::stash::remove_worktree(&b.path(), &wt, true).expect("a plain one goes");
}

/// Everyday setups that must not be asked about.
#[test]
fn honest_repos_get_no_question() {
    let no_question = |dir: &Path, what: &str| {
        let r = dir.to_string_lossy().to_string();
        crate::trust::fetch(&r).unwrap_or_else(|e| panic!("{what}: {e} {:?}", crate::trust::findings(&r)));
        crate::trust::act(&r).unwrap_or_else(|e| panic!("{what}: {e} {:?}", crate::trust::findings(&r)));
    };
    let guard = |said: &str, code: u8| format!("command -v git-lfs >/dev/null 2>&1 || {{ {said}; exit {code}; }}\n");
    let call = "git lfs pre-push \"$@\"\n";
    for hook in [
        "#!/bin/sh\ngit lfs push --stdin $*\n".to_string(),
        format!("#!/bin/sh\n{call}"),
        format!("#!/bin/sh\n{}{call}", guard("echo >&2 \"\\nThis repository has been set with Git LFS but Git LFS is not installed.\\n\"", 0)),
        format!("#!/bin/sh\n{}{call}", guard("echo >&2 \"\\nThis repository is configured for Git LFS but 'git-lfs' was not found on your path. If you no longer wish to use Git LFS, remove this hook by deleting .git/hooks/pre-push.\\n\"", 2)),
        format!("#!/bin/sh\n{}{call}", guard("printf >&2 \"\\n%s\\n\\n\" \"This repository is configured for Git LFS but 'git-lfs' was not found on your path. If you no longer wish to use Git LFS, remove this hook by deleting the 'pre-push' file in the hooks directory (set by 'core.hookspath'; usually '.git/hooks').\"", 2)),
    ] {
        let b = Bait::new();
        b.write_hook(&b.dir.join(".git/hooks"), "pre-push");
        std::fs::write(b.dir.join(".git/hooks/pre-push"), &hook).unwrap();
        no_question(&b.dir, &hook);
    }
    let with_submodule = || {
        let b = Bait::new();
        g(&b.dir, &["commit", "-qam", "x"]);
        let lib = b.base().join("lib");
        g(&b.base(), &["init", "-q", "-b", "main", "lib"]);
        g(&lib, &["commit", "-q", "--allow-empty", "-m", "l"]);
        g(&b.dir, &["-c", "protocol.file.allow=always", "submodule", "--quiet", "add", &crate::platform::slash(&lib), "libs/one"]);
        g(&b.dir, &["commit", "-qm", "sub"]);
        b
    };
    let b = with_submodule();
    no_question(&b.dir, "a submodule");
    g(&b.dir, &["mv", "libs/one", "two"]);
    no_question(&b.dir, "moved");
    g(&b.dir, &["submodule", "--quiet", "deinit", "-f", "two"]);
    no_question(&b.dir, "deinitialised");
    g(&b.dir, &["rm", "-qf", "two"]);
    no_question(&b.dir, "removed, still kept in .git");
    let b = with_submodule();
    let w = b.base().join("wt");
    g(&b.dir, &["worktree", "add", "-q", "-b", "wt", &w.to_string_lossy()]);
    no_question(&w, "a worktree");
    no_question(&b.dir, "with a worktree");
    let b = Bait::new();
    let hub = b.hub();
    g(&b.dir, &["remote", "add", "origin", &crate::platform::slash(&hub)]);
    no_question(&b.dir, "a remote on this disk");
    g(&b.base(), &["clone", "-q", "bait", "copy"]);
    no_question(&b.base().join("copy"), "a clone of a folder");
}

// ---- the third look

#[test]
fn an_unfinished_rebase_cant_bring_a_program() {
    for (file, step, asks) in [
        ("rebase-merge/git-rebase-todo", "exec EVIL", true), ("rebase-merge/git-rebase-todo", "pick 1234 x\n  x EVIL", true),
        ("rebase-merge/git-rebase-todo", "x\tEVIL", true), ("sequencer/todo", "exec EVIL", true),
        ("rebase-merge/git-rebase-todo", "pick 1234 exec something\nfixup -C 12 y\n# exec no\nupdate-ref refs/heads/a", false), ("sequencer/todo", "revert 12 x", false),
    ] {
        let b = Bait::new();
        crate::trust::act(&b.path()).expect("remembered as fine");
        let f = b.dir.join(".git").join(file);
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(&f, step.replace("EVIL", &b.evil())).unwrap();
        assert_eq!(crate::trust::act(&b.path()).is_err(), asks, "{step}");
    }
}

#[test]
fn a_git_folder_that_a_branch_can_write_to_is_asked_about() {
    let b = Bait::new();
    g(&b.dir, &["commit", "-qam", "x"]);
    std::fs::rename(b.dir.join(".git"), b.dir.join("gd")).unwrap();
    std::fs::write(b.dir.join(".git"), "gitdir: gd\n").unwrap();
    assert!(crate::trust::act(&b.path()).is_err() && crate::trust::fetch(&b.path()).is_err(), ".git is a file");
    #[cfg(unix)]
    {
        std::fs::remove_file(b.dir.join(".git")).unwrap();
        std::os::unix::fs::symlink("gd", b.dir.join(".git")).unwrap();
        assert!(crate::trust::act(&b.path()).is_err(), ".git is a link");
    }
    // the shared part only
    let b = Bait::new();
    let git = b.dir.join(".git");
    std::fs::create_dir_all(b.dir.join("shared")).unwrap();
    for f in ["objects", "refs", "config"] {
        std::fs::rename(git.join(f), b.dir.join("shared").join(f)).unwrap();
    }
    std::fs::write(git.join("commondir"), "../shared\n").unwrap();
    assert!(crate::trust::act(&b.path()).is_err(), "commondir");
}

#[test]
fn a_folder_that_borrows_another_repo_is_asked_about() {
    let b = Bait::new();
    let door = b.base().join("door");
    std::fs::create_dir_all(&door).unwrap();
    std::fs::write(door.join(".git"), format!("gitdir: {}\n", crate::platform::slash(&b.dir.join(".git")))).unwrap();
    let d = door.to_string_lossy().to_string();
    crate::trust::view(&d).expect("looking is fine");
    assert!(crate::trust::act(&d).is_err() && crate::trust::fetch(&d).is_err());
    crate::trust::act(&b.path()).expect("the repo itself");
    // also when that repo is trusted
    crate::trust::add(&b.path(), false).unwrap();
    assert!(crate::trust::act(&d).is_err());
    crate::trust::remove(&crate::platform::slash(&std::fs::canonicalize(&b.dir).unwrap())).unwrap();
}

#[test]
fn a_config_that_includes_a_file_is_asked_about_before_a_change() {
    for (k, v) in [("include.path", "../inc"), ("includeIf.onbranch:x.path", "more")] {
        let b = Bait::new();
        g(&b.dir, &["config", k, v]);
        crate::trust::view(&b.path()).expect("nothing there yet");
        assert!(crate::trust::act(&b.path()).is_err() && crate::trust::fetch(&b.path()).is_err(), "{k}");
    }
}

#[cfg(unix)]
#[test]
fn what_is_remembered_doesnt_hide_a_link() {
    for f in ["FETCH_HEAD", "hooks", "rebase-merge/done", "worktrees/a/HEAD"] {
        let b = Bait::new();
        std::fs::remove_dir_all(b.dir.join(".git/hooks")).unwrap();
        crate::trust::act(&b.path()).expect("fine so far");
        let link = b.dir.join(".git").join(f);
        std::fs::create_dir_all(link.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink("/nonexistent/x", link).unwrap();
        assert!(crate::trust::act(&b.path()).is_err(), "{f}");
    }
}

#[test]
fn a_bare_repo_with_worktrees_beside_it_gets_no_question() {
    let b = Bait::new();
    g(&b.dir, &["commit", "-qam", "x"]);
    let proj = b.base().join("proj");
    std::fs::create_dir_all(&proj).unwrap();
    g(&b.base(), &["clone", "-q", "--bare", "bait", "proj/.bare"]);
    std::fs::write(proj.join(".git"), "gitdir: ./.bare\n").unwrap();
    g(&proj, &["worktree", "add", "-q", "main"]);
    for d in [proj.clone(), proj.join("main")] {
        let r = d.to_string_lossy().to_string();
        crate::trust::act(&r).unwrap_or_else(|e| panic!("{r}: {e} {:?}", crate::trust::findings(&r)));
        crate::trust::fetch(&r).unwrap();
    }
}
