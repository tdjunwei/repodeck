// Starts (and abandons) a device sign-in to check the client IDs are accepted.
use repo_deck_lib::accounts::{providers, Provider};
fn main() {
    for (p, host) in [(Provider::Github, "github.com"), (Provider::Gitlab, "gitlab.com")] {
        let id = providers::client_id_for(p, host, None).unwrap();
        match providers::device_start(p, host, &id) {
            Ok(s) => println!("{host}: ok, code {} chars, page {}", s.user_code.len(), s.verification_uri.split('?').next().unwrap_or("")),
            Err(e) => println!("{host}: error {e}"),
        }
    }
}
