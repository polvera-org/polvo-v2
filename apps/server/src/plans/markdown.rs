//! Structural Markdown scan for `.plan` files.
//!
//! Only document-level ATX headings and fenced blocks are considered. Content
//! inside a fence is never treated as a nested flow or heading.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarkdownPlan {
    pub titles: Vec<String>,
    pub summary: Option<String>,
    pub flow_blocks: Vec<String>,
}

pub fn scan_plan_markdown(source: &str) -> MarkdownPlan {
    let mut titles = Vec::new();
    let mut flow_blocks = Vec::new();
    let mut summary_lines: Option<Vec<String>> = None;
    let mut in_summary = false;
    let mut fence: Option<OpenFence> = None;
    let mut fence_body = String::new();
    let mut list_indent: Option<usize> = None;

    for raw in source.lines() {
        let line = raw.trim_end_matches('\r');
        if let Some(open) = fence.as_ref() {
            if is_close_fence(line, open) {
                if open.top_level && open.lang == "polvo:flow" {
                    flow_blocks.push(trim_fence_body(&fence_body));
                }
                fence = None;
                fence_body.clear();
            } else {
                fence_body.push_str(line);
                fence_body.push('\n');
            }
            continue;
        }

        update_list_state(line, &mut list_indent);
        let top_level = list_indent.is_none() && !is_blockquote(line);

        if let Some(open) = open_fence(line, top_level) {
            fence = Some(open);
            continue;
        }

        if !top_level {
            if in_summary {
                push_summary_line(&mut summary_lines, line);
            }
            continue;
        }

        if let Some((depth, text)) = atx_heading(line) {
            if in_summary && depth <= 2 {
                in_summary = false;
            }
            if depth == 2 && is_executive_summary(&text) {
                in_summary = true;
                summary_lines = Some(Vec::new());
            }
            if depth == 1 && !text.is_empty() {
                titles.push(text);
            }
            continue;
        }

        if in_summary {
            push_summary_line(&mut summary_lines, line);
        }
    }

    MarkdownPlan {
        titles,
        summary: finish_summary(summary_lines),
        flow_blocks,
    }
}

#[derive(Debug, Clone)]
struct OpenFence {
    marker: char,
    len: usize,
    lang: String,
    top_level: bool,
}

fn open_fence(line: &str, top_level: bool) -> Option<OpenFence> {
    let (indent, rest) = indent_and_rest(line)?;
    if indent > 3 {
        return None;
    }
    let marker = rest.chars().next()?;
    if marker != '`' && marker != '~' {
        return None;
    }
    let len = rest.chars().take_while(|&c| c == marker).count();
    if len < 3 {
        return None;
    }
    let info = rest[len..].trim();
    if marker == '`' && info.contains('`') {
        return None;
    }
    let lang = info.split_whitespace().next().unwrap_or("").to_string();
    Some(OpenFence {
        marker,
        len,
        lang,
        top_level: top_level && indent <= 3,
    })
}

fn is_close_fence(line: &str, open: &OpenFence) -> bool {
    let Some((indent, rest)) = indent_and_rest(line) else {
        return false;
    };
    if indent > 3 {
        return false;
    }
    let len = rest.chars().take_while(|&c| c == open.marker).count();
    len >= open.len && rest[len..].trim().is_empty()
}

fn atx_heading(line: &str) -> Option<(usize, String)> {
    let (indent, rest) = indent_and_rest(line)?;
    if indent > 3 {
        return None;
    }
    let depth = rest.chars().take_while(|&c| c == '#').count();
    if depth == 0 || depth > 6 {
        return None;
    }
    let after = &rest[depth..];
    if !after.starts_with(' ') && !after.is_empty() {
        return None;
    }
    let text = strip_closing_hashes(after.trim());
    Some((depth, text))
}

fn strip_closing_hashes(text: &str) -> String {
    let trimmed = text.trim_end();
    let without = trimmed.trim_end_matches('#').trim_end();
    if without.len() < trimmed.len()
        && (without.is_empty() || trimmed[without.len()..].starts_with('#'))
    {
        without.to_string()
    } else {
        trimmed.to_string()
    }
}

fn is_executive_summary(text: &str) -> bool {
    text.eq_ignore_ascii_case("executive summary")
}

fn is_blockquote(line: &str) -> bool {
    indent_and_rest(line)
        .map(|(_, rest)| rest.starts_with('>'))
        .unwrap_or(false)
}

fn update_list_state(line: &str, list_indent: &mut Option<usize>) {
    if line.trim().is_empty() {
        return;
    }
    let indent = leading_spaces(line);
    if let Some(marker_indent) = list_marker_indent(line) {
        *list_indent = Some(marker_indent);
        return;
    }
    if let Some(open) = *list_indent {
        if indent > open {
            return;
        }
        *list_indent = None;
    }
}

fn list_marker_indent(line: &str) -> Option<usize> {
    let indent = leading_spaces(line);
    if indent > 3 {
        return None;
    }
    let rest = &line[indent..];
    let bytes = rest.as_bytes();
    if bytes.len() >= 2 && matches!(bytes[0], b'-' | b'*' | b'+') && bytes[1] == b' ' {
        return Some(indent);
    }
    let digits = bytes.iter().take_while(|b| b.is_ascii_digit()).count();
    if digits > 0
        && digits <= 9
        && bytes.get(digits) == Some(&b'.')
        && bytes.get(digits + 1) == Some(&b' ')
    {
        return Some(indent);
    }
    None
}

fn indent_and_rest(line: &str) -> Option<(usize, &str)> {
    if line.starts_with('\t') {
        return None;
    }
    let indent = leading_spaces(line);
    Some((indent, &line[indent..]))
}

fn leading_spaces(line: &str) -> usize {
    line.chars().take_while(|&c| c == ' ').count()
}

fn push_summary_line(summary_lines: &mut Option<Vec<String>>, line: &str) {
    if let Some(lines) = summary_lines.as_mut() {
        lines.push(line.to_string());
    }
}

fn finish_summary(summary_lines: Option<Vec<String>>) -> Option<String> {
    let text = summary_lines?.join("\n").trim().to_string();
    if text.is_empty() { None } else { Some(text) }
}

fn trim_fence_body(body: &str) -> String {
    body.trim_end_matches('\n').to_string()
}
