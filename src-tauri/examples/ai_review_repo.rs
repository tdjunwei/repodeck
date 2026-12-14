//! Print an AI review of a repo's staged changes: `cargo run --example ai_review_repo -- <repo>`.
fn main() {
    let repo = std::env::args().nth(1).expect("repo path");
    let s = repo_deck_lib::config::Settings::default();
    match repo_deck_lib::ai::review_staged(&s, &repo) {
        Ok(r) => {
            for f in r.findings {
                println!("[{}] {}:{:?} {}\n    {}\n", f.severity, f.file, f.line, f.title, f.detail);
            }
        }
        Err(e) => println!("error: {e}"),
    }
}
