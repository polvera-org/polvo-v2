//! The Markdown files of a wiki.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use anyhow::Result;

use crate::wiki::links::{ParsedNote, parse_markdown_note};

/// The path, size and time of each note. A wiki whose notes changed has another one.
pub(super) type NoteStamps = Vec<(PathBuf, u64, Option<SystemTime>)>;

pub fn collect_wiki_notes(wiki_dir: &Path) -> Result<Vec<ParsedNote>> {
    let mut notes = Vec::new();
    for (path, file) in note_files(wiki_dir)? {
        if let Ok(text) = std::fs::read_to_string(file) {
            notes.push(parse_markdown_note(&path, &text));
        }
    }
    Ok(notes)
}

pub(super) fn note_stamps(wiki_dir: &Path) -> Result<NoteStamps> {
    let files = note_files(wiki_dir)?.into_iter();
    Ok(files
        .filter_map(|(_, file)| {
            let about = std::fs::metadata(&file).ok()?;
            Some((file, about.len(), about.modified().ok()))
        })
        .collect())
}

/// The notes of a wiki, each with its path in the wiki and its file, in the order of the paths.
fn note_files(wiki_dir: &Path) -> Result<Vec<(String, PathBuf)>> {
    if !wiki_dir.is_dir() {
        return Ok(Vec::new());
    }
    let canon_base = std::fs::canonicalize(wiki_dir)?;
    let mut notes = Vec::new();
    walk_wiki(&canon_base, &canon_base, &mut notes);
    notes.sort();
    Ok(notes)
}

/// A folder that cannot be read, or that is deleted meanwhile, is left out.
fn walk_wiki(canon_base: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for path in entries.filter_map(|e| e.ok().map(|e| e.path())) {
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if name.starts_with('.') {
            continue;
        }
        // A link inside the wiki leads to notes that are found anyway, and could lead in a circle.
        let Ok(kind) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if kind.is_dir() {
            walk_wiki(canon_base, &path, out);
        } else if kind.is_file()
            && matches!(
                path.extension().and_then(|e| e.to_str()),
                Some("md" | "markdown")
            )
        {
            let rel = path
                .strip_prefix(canon_base)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            out.push((rel, path));
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs::{Permissions, set_permissions};
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    #[test]
    fn a_folder_that_cannot_be_read_does_not_hide_the_other_notes() {
        let wiki = tempfile::tempdir().unwrap();
        let locked = wiki.path().join("locked");
        std::fs::create_dir(&locked).unwrap();
        std::fs::write(wiki.path().join("a.md"), "# A\n").unwrap();
        set_permissions(&locked, Permissions::from_mode(0o000)).unwrap();

        let stamps = note_stamps(wiki.path());
        let notes = collect_wiki_notes(wiki.path());
        set_permissions(&locked, Permissions::from_mode(0o755)).unwrap();
        assert_eq!(stamps.unwrap().len(), 1);
        assert_eq!(notes.unwrap().len(), 1);
    }
}
