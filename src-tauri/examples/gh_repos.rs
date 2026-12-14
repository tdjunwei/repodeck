// Lists what the GitHub tab of the Clone dialog will show (read-only).
fn main() {
    match repo_deck_lib::smoke::gh() {
        Ok(r) => {
            println!("gh account: {} · {} repos", r.login, r.repos.len());
            let mut owners: Vec<_> = r.repos.iter().map(|x| x.owner.clone()).collect();
            owners.dedup();
            println!("owners (first 8): {:?}", owners.iter().take(8).collect::<Vec<_>>());
        }
        Err(e) => println!("error: {e}"),
    }
}
