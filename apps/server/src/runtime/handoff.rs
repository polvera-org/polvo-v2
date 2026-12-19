use crate::storage::Storage;

const MAX_HANDOFF_CHARS: usize = 12_000;

pub fn maybe_handoff_prompt(
    storage: Option<&Storage>,
    space_id: &str,
    thread_id: &str,
    native_session_id: Option<&str>,
    user_text: &str,
) -> String {
    if native_session_id.is_some_and(|id| !id.trim().is_empty()) {
        return user_text.to_string();
    }
    let Some(storage) = storage else {
        return user_text.to_string();
    };
    let Ok(snapshot) = storage.get_thread_snapshot(space_id, thread_id) else {
        return user_text.to_string();
    };
    let prior: Vec<_> = snapshot
        .messages
        .iter()
        .filter(|m| m.role == "user" || m.role == "assistant")
        .filter(|m| !m.text.trim().is_empty())
        .collect();
    if prior.len() <= 1 {
        return user_text.to_string();
    }
    let mut summary = String::from(
        "Continue from this conversation summary. Visible history stays in Polvo; native session state was reset after a harness or session change.\n\n",
    );
    for message in prior.iter().rev().skip(1).rev() {
        summary.push_str(&format!("{}: {}\n", message.role, message.text.trim()));
        if summary.len() > MAX_HANDOFF_CHARS {
            summary = compact_tail(&summary, MAX_HANDOFF_CHARS);
            break;
        }
    }
    format!("{summary}\nCurrent user message:\n{user_text}")
}

fn compact_tail(text: &str, max: usize) -> String {
    if text.len() <= max {
        return text.to_string();
    }
    let start = text.len().saturating_sub(max);
    format!("…{}", &text[start..])
}

#[cfg(test)]
mod tests {
    use super::compact_tail;

    #[test]
    fn compact_tail_keeps_the_end() {
        let text = "abcdefghijklmnopqrstuvwxyz";
        assert_eq!(compact_tail(text, 5), "…vwxyz");
    }
}
