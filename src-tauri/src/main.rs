// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // `repo-deck credential get|store|erase`: answer git and exit, no window.
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("credential") {
        repo_deck_lib::credential_helper(args.get(2).map(String::as_str).unwrap_or(""));
        return;
    }
    repo_deck_lib::run()
}
