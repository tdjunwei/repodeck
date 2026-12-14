//! Smoke test against the repos on this machine. Ignored by default:
//!   REPO_DECK_ROOT=/Applications/www cargo test --test real_repos -- --ignored --nocapture

use std::time::Instant;

#[test]
#[ignore]
fn scan_status_and_graph_on_real_repos() {
    let root = std::env::var("REPO_DECK_ROOT").unwrap_or_else(|_| "/Applications/www".into());
    let t = Instant::now();
    let repos = repo_deck_lib::smoke::scan(&root, 3);
    println!("scan: {} repos in {:?}", repos.len(), t.elapsed());
    assert!(!repos.is_empty());

    let t = Instant::now();
    let statuses = repo_deck_lib::smoke::statuses(&repos);
    println!("status: {} repos in {:?}", statuses.len(), t.elapsed());
    let errors: Vec<_> = statuses.iter().filter(|s| s.error.is_some()).collect();
    for s in &errors {
        println!("  status error {}: {:?}", s.path, s.error);
    }
    let dirty = statuses
        .iter()
        .filter(|s| s.staged + s.unstaged + s.untracked > 0)
        .count();
    println!("  dirty: {dirty}");

    // the repo with the longest history is a good stress test for the graph
    for path in repos.iter().take(200) {
        let t = Instant::now();
        let g = repo_deck_lib::smoke::graph(path, 1500).expect("graph");
        let el = t.elapsed();
        if el.as_millis() > 150 {
            println!("graph slow: {path} rows={} width={} {:?}", g.rows.len(), g.width, el);
        }
        assert!(g.rows.iter().all(|r| r.col < g.width.max(1)), "{path}: node outside graph width");
    }
    println!("graphs ok");
}
