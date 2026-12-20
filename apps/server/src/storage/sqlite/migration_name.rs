//! The file name rule for migrations: `<UTC YYYYMMDDHHMM>_<what_it_does>.sql`.
//!
//! `build.rs` includes this file too, so it must only use `std`.

/// Returns the migration name (the file name without `.sql`), or why the file
/// name is not accepted.
pub fn parse_migration_file_name(file_name: &str) -> Result<&str, String> {
    let fail = |why: &str| {
        Err(format!(
            "migration file `{file_name}` {why}; expected `<UTC YYYYMMDDHHMM>_<what_it_does>.sql`, \
             for example `202601311530_add_thread_labels.sql`"
        ))
    };
    let Some(name) = file_name.strip_suffix(".sql") else {
        return fail("does not end in `.sql`");
    };
    let Some((stamp, label)) = name.split_once('_') else {
        return fail("has no `_` after the timestamp");
    };
    if stamp.len() != 12 || !stamp.bytes().all(|b| b.is_ascii_digit()) {
        return fail("does not start with a 12-digit timestamp");
    }
    let part = |from: usize, to: usize| stamp[from..to].parse::<u32>().unwrap_or(u32::MAX);
    let (month, day, hour, minute) = (part(4, 6), part(6, 8), part(8, 10), part(10, 12));
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || hour > 23 || minute > 59 {
        return fail("has a timestamp that is not a date and time");
    }
    let word_ok = |word: &str| {
        !word.is_empty()
            && word
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
    };
    if !label.split('_').all(word_ok) {
        return fail("needs a lowercase `snake_case` description");
    }
    Ok(name)
}
