//! Read-only check of the pull request code against a real repo:
//! cargo run --example pulls_check -- <repo path>
fn main() {
    let repo = std::env::args().nth(1).expect("repo path");
    println!("site: {:?}", repo_deck_lib::pulls::site(&repo));
    println!("commit url: {:?}", repo_deck_lib::pulls::commit_url(&repo, "0123456789abcdef0123456789abcdef01234567"));
    let list = repo_deck_lib::pulls::list(&repo).expect("list");
    println!("open: {}", list.len());
    if let Some(p) = list.first() {
        let d = repo_deck_lib::pulls::detail(&repo, p.number).expect("detail");
        println!("#{} {} files={} conv={} checks={} methods={:?} mergeable={:?}", p.number, p.title, d.files.len(), d.conversation.len(), d.checks.len(), d.merge_methods, d.mergeable);
        let diff = repo_deck_lib::pulls::diff(&repo, p.number).expect("diff");
        println!("diff bytes: {}", diff.len());
    }
}
