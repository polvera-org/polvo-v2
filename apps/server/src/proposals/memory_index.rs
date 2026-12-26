use std::path::Path;

/// How much of MEMORY.md is in the prompt of every turn.
pub const MEMORY_MD_BYTES: usize = 6000;
const MAX_UNLINKED: usize = 24;

/// MEMORY.md as an agent gets it at the start of a turn. It links the rest of the agent's memory,
/// so this names only what it does not link.
pub fn compact_memory_for_launch(memory_md: &str, memory_dir: &Path) -> String {
    let text = memory_md.trim();
    let shown = first_lines(text, MEMORY_MD_BYTES);
    let mut out = if shown.is_empty() { "# Memory" } else { shown }.to_string();
    if shown.len() < text.len() {
        out.push_str(&format!(
            "\n\n[Cut here. MEMORY.md has {} bytes, and only the first {MEMORY_MD_BYTES} are loaded, so you do not see the rest. Before this turn ends, read the whole file and make it short: move details to topics in memory/ and what happened to log/, and link the topics.]",
            text.len()
        ));
    }
    let unlinked: Vec<String> = topics(memory_dir)
        .into_iter()
        .filter(|topic| !shown.contains(topic.as_str()))
        .collect();
    if unlinked.is_empty() {
        return out;
    }
    out.push_str("\n\n[MEMORY.md does not link these. Link what is still useful:]");
    for topic in unlinked.iter().take(MAX_UNLINKED) {
        out.push_str("\n- ");
        out.push_str(topic);
    }
    if unlinked.len() > MAX_UNLINKED {
        out.push_str(&format!("\n- and {} more", unlinked.len() - MAX_UNLINKED));
    }
    out
}

/// The notes and folders at the top of `memory/`, as a link in MEMORY.md starts.
fn topics(memory_dir: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(memory_dir) else {
        return Vec::new();
    };
    let mut topics: Vec<String> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            if entry.file_type().ok()?.is_dir() {
                Some(format!("memory/{name}/"))
            } else {
                name.ends_with(".md").then(|| format!("memory/{name}"))
            }
        })
        .collect();
    topics.sort();
    topics
}

/// Whole lines, unless one line takes most of the space.
fn first_lines(text: &str, max: usize) -> &str {
    if text.len() <= max {
        return text;
    }
    let mut end = max;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    match text[..end].rfind('\n') {
        Some(line_end) if line_end > max / 2 => &text[..line_end],
        _ => &text[..end],
    }
}
