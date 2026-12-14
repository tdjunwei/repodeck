//! Agent sessions for some folders: cargo run --example agents_check -- <folder>...
fn main() {
    let roots: Vec<String> = std::env::args().skip(1).collect();
    let t = std::time::Instant::now();
    let s = repo_deck_lib::agents::sessions(&roots);
    println!("{} sessions in {:?}", s.len(), t.elapsed());
    for x in s.iter().take(6) {
        println!("{:?} {:?} running={} cwd={} title={:.50}", x.tool, x.state, x.running, x.cwd, x.title);
    }
    let t = std::time::Instant::now();
    let _ = repo_deck_lib::agents::sessions(&roots);
    println!("again (cached): {:?}", t.elapsed());
}
