// Test fixture: `set <key> <token>` or `delete <key>` in RepoDeck's Keychain service.
use repo_deck_lib::accounts::{Keychain, Secret, SecretStore};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    match a.get(1).map(String::as_str) {
        Some("set") => Keychain.set(&a[2], &Secret { access_token: a[3].clone(), refresh_token: None, expires_at: None }).unwrap(),
        Some("delete") => Keychain.delete(&a[2]).unwrap(),
        _ => eprintln!("usage"),
    }
}
