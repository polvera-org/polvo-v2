/// Merge only unambiguous concurrent edits: identical result, one-sided change,
/// or both sides appending different suffixes onto the same base.
pub fn merge_unambiguous(base: &str, current: &str, proposed: &str) -> Option<String> {
    if current == proposed {
        return Some(current.to_string());
    }
    if current == base {
        return Some(proposed.to_string());
    }
    if proposed == base {
        return Some(current.to_string());
    }
    if !current.starts_with(base) {
        return None;
    }
    let prop_suf = proposed.strip_prefix(base)?;
    // Two independent appends: keep current then proposed suffix.
    let mut out = current.to_string();
    if !out.ends_with('\n') && !prop_suf.starts_with('\n') {
        out.push('\n');
    }
    out.push_str(prop_suf);
    Some(out)
}
