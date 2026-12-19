use std::path::Path;

const MEMORY_INDEX_CHARS: usize = 2400;
const MAX_LINKED_NOTES: usize = 24;

/// Compact launch memory: keep MEMORY.md short and list linked notes without dumping bodies.
pub fn compact_memory_for_launch(memory_md: &str, memory_dir: &Path) -> String {
    let mut out = String::new();
    let trimmed = memory_md.trim();
    if trimmed.is_empty() {
        out.push_str("# Memory\n");
    } else if trimmed.len() <= MEMORY_INDEX_CHARS {
        out.push_str(trimmed);
    } else {
        out.push_str(&truncate_chars(trimmed, MEMORY_INDEX_CHARS));
        out.push_str("\n\nLonger notes live under memory/. Fetch them on demand.");
    }
    let notes = list_memory_notes(memory_dir);
    if notes.is_empty() {
        return out;
    }
    out.push_str("\n\nLinked memory notes:\n");
    for note in notes.iter().take(MAX_LINKED_NOTES) {
        out.push_str("- ");
        out.push_str(note);
        out.push('\n');
    }
    if notes.len() > MAX_LINKED_NOTES {
        out.push_str(&format!(
            "... and {} more notes\n",
            notes.len() - MAX_LINKED_NOTES
        ));
    }
    out.push_str(
        "Read a linked note when it is relevant; do not assume the index contains the full text.",
    );
    out
}

fn list_memory_notes(memory_dir: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(memory_dir) else {
        return Vec::new();
    };
    let mut notes = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("md") {
            continue;
        }
        if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
            notes.push(format!("memory/{name}"));
        }
    }
    notes.sort();
    notes
}

fn truncate_chars(text: &str, max: usize) -> String {
    if text.len() <= max {
        return text.to_string();
    }
    let mut end = max;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}…", &text[..end])
}
