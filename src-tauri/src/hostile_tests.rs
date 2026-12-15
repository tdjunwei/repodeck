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
            }
            let _ = (crate::commit::is_pushed(r, sha), crate::commit::reword_info(r, sha));
        }
        for f in &st.files {
            let _ = crate::repo::worktree_file_diff(r, &f.path, f.untracked);
        }
        for f in ["a.txt", "b.txt"] {
            let _ = (crate::repo::worktree_file_diff(r, f, false), crate::repo::worktree_file_diff(r, f, true));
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
    assert!(crate::repo::worktree_file_diff(&b.path(), "log.txt", true).unwrap().contains("too large"));
    assert!(t.elapsed().as_secs() < 20);
}
