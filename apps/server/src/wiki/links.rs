use std::collections::HashMap;
use std::path::Path;

use anyhow::Result;

use crate::spaces::schema::sha256_hex;
use crate::types::WikiLinkItem;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedLink {
    pub raw_target: String,
    pub display_text: String,
    pub heading: Option<String>,
    pub is_wiki_link: bool,
}

#[derive(Debug, Clone)]
pub struct ParsedNote {
    pub path: String, // relative to wiki/, e.g. "architecture.md"
    pub title: String,
    pub headings: Vec<String>,
    pub excerpt: String,
    pub links: Vec<ParsedLink>,
    pub revision: String,
    pub body: String,
}

#[derive(Debug, Clone)]
pub struct RenamePatch {
    pub path: String,
    pub expected_revision: String,
    pub updated_text: String,
}

/// Parse a Markdown note under `wiki/`, extracting title, headings, excerpt, and links
/// (both `[[wiki links]]` and relative `[text](target.md#heading)` links) while ignoring
/// fenced code blocks and inline code spans.
pub fn parse_markdown_note(rel_path: &str, content: &str) -> ParsedNote {
    let revision = sha256_hex(content.as_bytes());
    let mut title: Option<String> = None;
    let mut headings = Vec::new();
    let mut excerpt_lines = Vec::new();
    let mut links = Vec::new();

    let mut in_fence = false;
    let mut fence_char = '`';
    let mut fence_len = 0usize;

    for line in content.lines() {
        let trimmed = line.trim_start();
        if !in_fence {
            if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
                let fc = trimmed.chars().next().unwrap_or('`');
                let count = trimmed.chars().take_while(|&c| c == fc).count();
                if count >= 3 {
                    in_fence = true;
                    fence_char = fc;
                    fence_len = count;
                    continue;
                }
            }
        } else {
            let count = trimmed.chars().take_while(|&c| c == fence_char).count();
            if count >= fence_len && trimmed[count..].trim().is_empty() {
                in_fence = false;
            }
            continue;
        }

        if let Some(h) = trimmed.strip_prefix("# ") {
            let h_text = h.trim().to_string();
            if title.is_none() && !h_text.is_empty() {
                title = Some(h_text.clone());
            }
            headings.push(h_text);
        } else if trimmed.starts_with("##") {
            let hashes = trimmed.chars().take_while(|&c| c == '#').count();
            if hashes <= 6 && trimmed.as_bytes().get(hashes) == Some(&b' ') {
                let h_text = trimmed[hashes + 1..].trim().to_string();
                if !h_text.is_empty() {
                    headings.push(h_text);
                }
            }
        } else if excerpt_lines.len() < 3 && !trimmed.is_empty() && !trimmed.starts_with("---") {
            excerpt_lines.push(trimmed.to_string());
        }

        // Strip inline code spans (`...`) before extracting links
        let cleaned = strip_inline_code(line);
        extract_wiki_links(&cleaned, &mut links);
        extract_markdown_links(&cleaned, &mut links);
    }

    let fallback_title = Path::new(rel_path)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(rel_path)
        .to_string();

    let excerpt = excerpt_lines.join(" ");
    let excerpt = if excerpt.chars().count() > 220 {
        format!("{}...", excerpt.chars().take(217).collect::<String>())
    } else {
        excerpt
    };

    ParsedNote {
        path: rel_path.to_string(),
        title: title.unwrap_or(fallback_title),
        headings,
        excerpt,
        links,
        revision,
        body: content.to_string(),
    }
}

fn strip_inline_code(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut in_code = false;
    for ch in line.chars() {
        if ch == '`' {
            in_code = !in_code;
            continue;
        }
        if !in_code {
            out.push(ch);
        }
    }
    out
}

fn extract_wiki_links(line: &str, out: &mut Vec<ParsedLink>) {
    let bytes = line.as_bytes();
    let mut i = 0;
    while i + 1 < bytes.len() {
        if bytes[i] == b'[' && bytes[i + 1] == b'[' {
            let Some(end_rel) = line[i + 2..].find("]]") else {
                return;
            };
            let inner = &line[i + 2..i + 2 + end_rel];
            if !inner.trim().is_empty() {
                let (target_part, alias) = match inner.split_once('|') {
                    Some((t, a)) => (t.trim(), a.trim()),
                    None => (inner.trim(), inner.trim()),
                };
                let (raw_target, heading) = match target_part.split_once('#') {
                    Some((t, h)) => (t.trim().to_string(), Some(h.trim().to_string())),
                    None => (target_part.to_string(), None),
                };
                let display = if alias.is_empty() {
                    raw_target.clone()
                } else {
                    alias.to_string()
                };
                if !raw_target.is_empty() && !is_address_in_note_link(&raw_target) {
                    out.push(ParsedLink {
                        raw_target,
                        display_text: display,
                        heading,
                        is_wiki_link: true,
                    });
                }
            }
            i = i + 2 + end_rel + 2;
            continue;
        }
        i += 1;
    }
}

/// Reads each part of the line a fixed number of times, however many brackets stay open: a link that is
/// read is passed over, one that holds another ends at that one, and after one that never ends nothing can.
fn extract_markdown_links(line: &str, out: &mut Vec<ParsedLink>) {
    if !line.contains("](") {
        return;
    }
    let line = &pictures_as_words(line);
    let pairs = bracket_pairs(line);
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] != b'[' || (i > 0 && bytes[i - 1] == b'[') {
            i += 1;
            continue;
        }
        let Some(close_bracket) = line[i + 1..].find("](") else {
            return;
        };
        let label = &line[i + 1..i + 1 + close_bracket];
        let after = i + 1 + close_bracket + 2;
        match read_address(line, after, &pairs) {
            Address::Closed { address, end } => {
                if !is_address(address) && !address.starts_with('#') && !address.ends_with('/') {
                    let (raw_target, heading) = match address.split_once('#') {
                        Some((t, h)) => (decode(t.trim()), Some(decode(h.trim()))),
                        None => (decode(address), None),
                    };
                    if !raw_target.is_empty() {
                        out.push(ParsedLink {
                            raw_target,
                            display_text: label.trim().to_string(),
                            heading,
                            is_wiki_link: false,
                        });
                    }
                }
                i = end;
            }
            // That inner link is the real one, so read on from here.
            Address::HoldsLink => i = after,
            Address::Open => return,
        }
    }
}

/// Puts the words of each picture in its place: it is no link, but it can stand in the words of one.
fn pictures_as_words(line: &str) -> String {
    let pairs = bracket_pairs(line);
    let mut out = String::with_capacity(line.len());
    let mut done = 0;
    while let Some(start) = line[done..].find("![") {
        let words = done + start + 2;
        out.push_str(&line[done..words - 2]);
        done = words;
        // The words end at the first `](`, and hold no other bracket that opens.
        let words_end = line[words..]
            .match_indices(['[', ']'])
            .map(|(i, _)| words + i)
            .find(|&i| line[i..].starts_with('[') || line[i..].starts_with("]("))
            .filter(|&i| line[i..].starts_with(']'));
        if let Some(words_end) = words_end {
            match read_address(line, words_end + 2, &pairs) {
                Address::Closed { end, .. } => {
                    out.push_str(&line[words..words_end]);
                    done = end;
                    continue;
                }
                Address::HoldsLink => {}
                Address::Open => {
                    out.push_str("![");
                    break;
                }
            }
        }
        out.push_str("![");
    }
    out + &line[done..]
}

/// For each `(` in the line, by its place, where the `)` of the same pair is.
fn bracket_pairs(line: &str) -> Vec<Option<usize>> {
    let mut pairs = vec![None; line.len()];
    let mut open = Vec::new();
    for (i, byte) in line.bytes().enumerate() {
        match byte {
            b'(' => open.push(i),
            b')' => {
                if let Some(start) = open.pop() {
                    pairs[start] = Some(i);
                }
            }
            _ => {}
        }
    }
    pairs
}

/// What stands in the round brackets of a Markdown link.
enum Address<'a> {
    /// The address, without `<…>` or a title, and the place after the `)`.
    Closed { address: &'a str, end: usize },
    /// Another link stands where the address should, as in `[S]([name](url))`.
    HoldsLink,
    /// No `)` follows.
    Open,
}

/// Reads the round brackets of a link, from the place `after` their `(`. They end where they add up, or
/// else at the first `)`. Those in `<…>` or in a title do not count.
fn read_address<'a>(line: &'a str, after: usize, pairs: &[Option<usize>]) -> Address<'a> {
    let start = line.len() - line[after..].trim_start().len();
    let in_angles = line[start..].strip_prefix('<').and_then(|rest| {
        let end = rest.find(['<', '>'])?;
        rest[end..].starts_with('>').then(|| &rest[..end])
    });
    let is_web = is_address(&line[start..]);
    if !is_web && in_angles.is_some_and(|address| address.contains("](")) {
        return Address::HoldsLink;
    }
    let from = start + in_angles.map_or(0, |address| address.len() + 2);
    let closed = |address_end: usize, bracket: usize| Address::Closed {
        address: in_angles.unwrap_or(&line[start..address_end]).trim(),
        end: bracket + 1,
    };
    let pair = pairs[after - 1].filter(|_| in_angles.is_none());
    // The first quote that is no title, and where it closes.
    let mut quote = None;
    let mut before = '(';
    for (i, c) in line[from..].char_indices() {
        let i = from + i;
        match c {
            '"' | '\'' if before == ' ' => {
                let close = closing_quote(line, i);
                let rest = line.get(close + 1..).unwrap_or("").trim_start();
                if rest.starts_with(')') {
                    return closed(i, line.len() - rest.len());
                }
                quote = quote.or(Some((i, close)));
            }
            ']' if !is_web && in_angles.is_none() && line[i..].starts_with("](") => {
                return Address::HoldsLink;
            }
            ')' if pair.is_none_or(|pair| pair == i) => {
                // A title that was never closed is not part of the address either.
                let unclosed = quote.filter(|&(_, close)| close > i);
                return closed(unclosed.map_or(i, |(open, _)| open), i);
            }
            _ => {}
        }
        before = c;
    }
    Address::Open
}

/// Where the quote that opens at `open` closes, or the end of the line.
fn closing_quote(line: &str, open: usize) -> usize {
    let bytes = line.as_bytes();
    (open + 1..bytes.len())
        .find(|&i| bytes[i] == bytes[open] && bytes[i - 1] != b'\\')
        .unwrap_or(bytes.len())
}

/// `https:`, `mailto:`, `//host` and the like: an address, not a note. A name can have a colon with
/// a space after it, as in `Decision: use SQLite`. The `<` before an address does not count: it is still
/// there when the address has a `<` too, as in `<https://a.b/\<id\>>`.
fn is_address(target: &str) -> bool {
    let target = target.trim_start_matches(['<', ' ']);
    target.starts_with("//") || split_scheme(target).is_some()
}

/// Between `[[` and `]]` stands a name, and `ADR:12` is one: only `//host`, `scheme://`, `mailto:` and
/// `tel:` are addresses there. `isAddress` in the web app's `noteLink.ts` is the same rule. Change them together.
fn is_address_in_note_link(name: &str) -> bool {
    name.starts_with("//")
        || split_scheme(name).is_some_and(|(scheme, rest)| {
            rest.starts_with("//")
                || scheme.eq_ignore_ascii_case("mailto")
                || scheme.eq_ignore_ascii_case("tel")
        })
}

fn split_scheme(target: &str) -> Option<(&str, &str)> {
    let end =
        target.find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.')))?;
    let rest = target[end..].strip_prefix(':')?;
    (end > 1 && !rest.starts_with(' ')).then(|| (&target[..end], rest))
}

fn decode(text: &str) -> String {
    percent_encoding::percent_decode_str(text)
        .decode_utf8_lossy()
        .into_owned()
}

/// Resolve all links across the wiki notes.
/// - Exact path match (relative to source note or `wiki/` root) wins.
/// - Otherwise matches by filename stem or title (case-insensitive).
/// - Ambiguous matches (>1 candidate) are preserved as `status = "ambiguous"`, `resolved_path = None`.
/// - Missing targets are preserved as `status = "unresolved"`, `resolved_path = None`.
pub fn resolve_links(notes: &[ParsedNote]) -> Vec<WikiLinkItem> {
    let mut by_path: HashMap<String, String> = HashMap::new();
    let mut by_stem: HashMap<String, Vec<String>> = HashMap::new();
    let mut by_title: HashMap<String, Vec<String>> = HashMap::new();

    for note in notes {
        let norm_path = note.path.to_lowercase();
        by_path.insert(norm_path, note.path.clone());

        if let Some(stem) = Path::new(&note.path).file_stem().and_then(|s| s.to_str()) {
            by_stem
                .entry(stem.to_lowercase())
                .or_default()
                .push(note.path.clone());
        }
        by_title
            .entry(note.title.to_lowercase())
            .or_default()
            .push(note.path.clone());
    }

    let mut out = Vec::new();
    for note in notes {
        let source_full = format!("wiki/{}", note.path);
        let source_dir = Path::new(&note.path).parent().unwrap_or(Path::new(""));

        for link in &note.links {
            let target_clean = link
                .raw_target
                .trim_start_matches("./")
                .trim_start_matches('/')
                .trim_start_matches("wiki/");
            let target_with_md = if target_clean.ends_with(".md") {
                target_clean.to_string()
            } else {
                format!("{target_clean}.md")
            };

            // 1. Relative to source note's directory
            let rel_candidate = if source_dir.as_os_str().is_empty() {
                target_with_md.clone()
            } else {
                format!(
                    "{}/{}",
                    source_dir.to_string_lossy().replace('\\', "/"),
                    target_with_md
                )
            };

            let (status, resolved_path) =
                if let Some(hit) = by_path.get(&rel_candidate.to_lowercase()) {
                    ("resolved".to_string(), Some(format!("wiki/{hit}")))
                } else if let Some(hit) = by_path.get(&target_with_md.to_lowercase()) {
                    ("resolved".to_string(), Some(format!("wiki/{hit}")))
                } else {
                    let key = target_clean.trim_end_matches(".md").to_lowercase();
                    let mut candidates: Vec<String> = Vec::new();
                    if let Some(v) = by_stem.get(&key) {
                        candidates.extend(v.iter().cloned());
                    }
                    if let Some(v) = by_title.get(&key) {
                        for p in v {
                            if !candidates.contains(p) {
                                candidates.push(p.clone());
                            }
                        }
                    }
                    match candidates.len() {
                        0 => ("unresolved".to_string(), None),
                        1 => (
                            "resolved".to_string(),
                            Some(format!("wiki/{}", candidates[0])),
                        ),
                        _ => ("ambiguous".to_string(), None),
                    }
                };

            out.push(WikiLinkItem {
                source_path: source_full.clone(),
                raw_target: link.raw_target.clone(),
                resolved_path,
                status,
                display_text: link.display_text.clone(),
                heading: link.heading.clone(),
            });
        }
    }
    out
}

/// Preview affected notes and rewritten Markdown text when renaming a wiki note from `old_rel` to `new_rel`.
pub fn preview_rename(wiki_dir: &Path, old_rel: &str, new_rel: &str) -> Result<Vec<RenamePatch>> {
    let old_stem = Path::new(old_rel)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(old_rel);
    let new_stem = Path::new(new_rel)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(new_rel);

    let mut patches = Vec::new();
    let notes = crate::wiki::notes::collect_wiki_notes(wiki_dir)?;
    for note in notes {
        let mut updated = note.body.clone();
        // Replace [[old_stem]] / [[old_stem|...]] / [[old_stem#...]] and (old_rel)
        updated = updated
            .replace(&format!("[[{old_stem}]]"), &format!("[[{new_stem}]]"))
            .replace(&format!("[[{old_stem}|"), &format!("[[{new_stem}|"))
            .replace(&format!("[[{old_stem}#"), &format!("[[{new_stem}#"))
            .replace(&format!("({old_rel})"), &format!("({new_rel})"))
            .replace(&format!("({old_rel}#"), &format!("({new_rel}#"));

        if updated != note.body {
            patches.push(RenamePatch {
                path: note.path,
                expected_revision: note.revision,
                updated_text: updated,
            });
        }
    }
    Ok(patches)
}
