//! How long reading repo statuses takes: cargo run --release --example status_timing -- <repo>...
fn main() {
    let paths: Vec<String> = std::env::args().skip(1).collect();
    let t = std::time::Instant::now();
    for p in &paths {
        let _ = repo_deck_lib::status::repo_status(p);
    }
    println!("{} repos one by one: {:?}", paths.len(), t.elapsed());
    let t = std::time::Instant::now();
    let _ = repo_deck_lib::status::repo_status(&paths[0]);
    println!("one repo ({}): {:?}", paths[0], t.elapsed());
}
