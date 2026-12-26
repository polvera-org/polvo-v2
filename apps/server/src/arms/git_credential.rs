//! Git asks for the password of the hub, and the arm answers with its token.

use std::io;
use std::path::PathBuf;

use anyhow::Result;

use super::join::{hub_file, joined_hub};

/// What `polvo arm git-credential` does. Git names the operation, and writes what it wants to log
/// in to as lines of `name=value`.
pub fn answer_git(operation: &str, data_dir: Option<PathBuf>) -> Result<()> {
    // Git also says `store` and `erase`: the token stays in the arm's own file, and only there.
    if operation != "get" {
        return Ok(());
    }
    let saved = hub_file(data_dir)
        .and_then(|file| joined_hub(&file))
        // Git then stops, and does not ask its user for a name and a password.
        .inspect_err(|_| println!("quit=1"))?;
    if asked_address(&io::read_to_string(io::stdin())?) == Some(saved.hub) {
        println!("username=arm\npassword={}", saved.token);
    }
    Ok(())
}

/// Compared as text with the saved address, so nothing here can read a host in another way than Git
/// does. For the same reason only `\n` ends a line: a host that ends with `\r` is another host.
fn asked_address(question: &str) -> Option<String> {
    let value = |name| {
        let mut lines = question.split('\n').filter_map(|line| line.split_once('='));
        lines.find(|(key, _)| *key == name).map(|(_, value)| value)
    };
    Some(format!("{}://{}", value("protocol")?, value("host")?))
}
