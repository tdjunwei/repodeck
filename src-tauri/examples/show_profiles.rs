// Prints the profiles RepoDeck sees on this machine (read-only).
fn main() {
    for p in repo_deck_lib::smoke::profiles().expect("profiles") {
        println!(
            "{:<8} {:<22} {:<12} {:<28} @{:<12} writable={} folders={:?} other={:?}",
            p.label,
            p.display_path,
            p.user_name.unwrap_or_default(),
            p.user_email.unwrap_or_default(),
            p.github_user.unwrap_or_default(),
            p.writable,
            p.folders,
            p.other_conditions
        );
    }
}
