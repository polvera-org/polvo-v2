//! Git asks for the password of the hub, and the arm answers with its token.

use std::io;
use std::path::PathBuf;

use anyhow::{Result, ensure};

use super::join::{SavedHub, hub_file, joined_hub};

/// What `polvo arm git-credential` does. Git names the operation, and writes what it wants to log
/// in to as lines of `name=value`.
pub fn answer_git(operation: &str, data_dir: Option<PathBuf>) -> Result<()> {
    // Git also says `store` and `erase`: the token stays in the arm's own file, and only there.
    if operation != "get" {
        return Ok(());
    }
    let saved = saved_hub(data_dir)
        // Git then stops, and does not ask its user for a name and a password.
        .inspect_err(|_| println!("quit=1"))?;
    if asked_address(&io::read_to_string(io::stdin())?).as_ref() == Some(&saved.hub) {
        println!("username=arm\npassword={}", saved.token);
    } else {
        eprintln!(
            "This computer joined the hub at {}, and has no password for another address.",
            saved.hub
        );
    }
    Ok(())
}

fn saved_hub(data_dir: Option<PathBuf>) -> Result<SavedHub> {
    // Git runs this in the clone, so a relative folder would be one of the space.
    let full = data_dir.as_ref().is_none_or(|folder| folder.is_absolute());
    ensure!(full, "--data-dir must be a full path");
    joined_hub(&hub_file(data_dir)?)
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
