//! Real round trip through the configured AI: a commit message and a review
//! of a small staged change in a throwaway repo.
use std::process::Command;

fn main() {
    let d = std::env::temp_dir().join(format!("repodeck-ai-check-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    let g = |a: &[&str]| assert!(Command::new("git").arg("-C").arg(&d).args(a).status().unwrap().success());
    g(&["init", "-q", "-b", "main"]);
    g(&["config", "user.name", "T"]);
    g(&["config", "user.email", "t@x"]);
    std::fs::write(d.join("calc.py"), "def div(a, b):\n    return a / b\n").unwrap();
    g(&["add", "."]);
    g(&["-c", "commit.gpgsign=false", "commit", "-qm", "feat: add calculator"]);
    std::fs::write(d.join("calc.py"), "def div(a, b):\n    return a / b\n\ndef avg(xs):\n    return sum(xs) / len(xs)\n").unwrap();
    std::fs::write(d.join(".env"), "SECRET=hunter2\n").unwrap();
    g(&["add", "."]);
    let repo = d.to_string_lossy().to_string();
    let s = repo_deck_lib::config::Settings::default();
    println!("status: {:?}", repo_deck_lib::ai::status(&s).active);
    let t = std::time::Instant::now();
    match repo_deck_lib::ai::commit_message(&s, &repo) {
        Ok(m) => println!("commit ({:.1}s): {:?} | body: {:?} | sent {:?} excluded {:?}", t.elapsed().as_secs_f32(), m.title, m.body, m.sent.files, m.sent.excluded),
        Err(e) => println!("commit error: {e}"),
    }
    let t = std::time::Instant::now();
    match repo_deck_lib::ai::review_staged(&s, &repo) {
        Ok(r) => {
            println!("review ({:.1}s): {} findings", t.elapsed().as_secs_f32(), r.findings.len());
            for f in r.findings {
                println!("  [{}] {}:{:?} {}", f.severity, f.file, f.line, f.title);
            }
        }
        Err(e) => println!("review error: {e}"),
    }
    let _ = std::fs::remove_dir_all(&d);
}
