/// Minimal unified diff for proposal cards. Not a full Myers implementation;
/// emits a single hunk covering the changed prefix/suffix window.
pub fn unified_diff(path: &str, old: &str, new: &str) -> String {
    if old == new {
        return format!("--- a/{path}\n+++ b/{path}\n");
    }
    let old_lines: Vec<&str> = split_keep(old);
    let new_lines: Vec<&str> = split_keep(new);
    let mut prefix = 0usize;
    while prefix < old_lines.len()
        && prefix < new_lines.len()
        && old_lines[prefix] == new_lines[prefix]
    {
        prefix += 1;
    }
    let mut old_end = old_lines.len();
    let mut new_end = new_lines.len();
    while old_end > prefix && new_end > prefix && old_lines[old_end - 1] == new_lines[new_end - 1] {
        old_end -= 1;
        new_end -= 1;
    }
    let ctx_start = prefix.saturating_sub(2);
    let old_ctx_end = (old_end + 2).min(old_lines.len());
    let new_ctx_end = (new_end + 2).min(new_lines.len());
    let mut out = format!("--- a/{path}\n+++ b/{path}\n");
    out.push_str(&format!(
        "@@ -{},{} +{},{} @@\n",
        ctx_start + 1,
        old_ctx_end - ctx_start,
        ctx_start + 1,
        new_ctx_end - ctx_start
    ));
    for line in &old_lines[ctx_start..prefix] {
        push_line(&mut out, ' ', line);
    }
    for line in &old_lines[prefix..old_end] {
        push_line(&mut out, '-', line);
    }
    for line in &new_lines[prefix..new_end] {
        push_line(&mut out, '+', line);
    }
    for line in &old_lines[old_end..old_ctx_end] {
        push_line(&mut out, ' ', line);
    }
    out
}

fn split_keep(text: &str) -> Vec<&str> {
    if text.is_empty() {
        return Vec::new();
    }
    text.split_inclusive('\n').collect()
}

fn push_line(out: &mut String, mark: char, line: &str) {
    out.push(mark);
    if line.ends_with('\n') {
        out.push_str(line);
    } else {
        out.push_str(line);
        out.push('\n');
        out.push_str("\\ No newline at end of file\n");
    }
}
