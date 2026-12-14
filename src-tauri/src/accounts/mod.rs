//! Hosting-service accounts: which services are connected, how, and the
//! secrets for them. Metadata lives in `accounts.json`; secrets only in the
//! macOS Keychain.

pub mod store;

pub use store::*;
