use super::handoff::history_entry;
use crate::types::{MessageRecord, MessageRole, RunState, ThreadSnapshot};

const MISSED_HEADER: &str = "The turns of these earlier messages failed before you did anything, so you may not have seen them. Take them into account too.\n\n";

/// The current message after the ones right before it whose turns failed before the agent did
/// anything, as when its sandbox did not start: its session may not have them.
pub(super) fn with_missed_messages(snapshot: &ThreadSnapshot, user_text: &str) -> String {
    let messages = &snapshot.messages;
    let current = messages
        .iter()
        .rposition(|m| m.role != MessageRole::Assistant)
        .unwrap_or(0);
    let missed = |message: &&MessageRecord| {
        let run = snapshot
            .runs
            .iter()
            .find(|run| Some(&run.id) == message.run_id.as_ref());
        message.role != MessageRole::Assistant
            && run.is_some_and(|run| {
                matches!(run.status, RunState::Failed | RunState::Interrupted)
                    && !snapshot.tools.iter().any(|tool| tool.run_id == run.id)
            })
    };
    let mut entries: Vec<String> = messages[..current]
        .iter()
        .rev()
        .take_while(missed)
        .map(|message| {
            let (writer, text) = history_entry(message);
            format!("{writer}: {text}\n\n")
        })
        .collect();
    if entries.is_empty() {
        return user_text.to_string();
    }
    entries.reverse();
    format!(
        "{MISSED_HEADER}{}Current message:\n{user_text}",
        entries.concat()
    )
}

#[cfg(test)]
mod tests {
    use super::MISSED_HEADER;
    use crate::runtime::handoff::maybe_handoff_prompt;
    use crate::storage::{NewMessage, Storage};
    use crate::types::{MessageRole, RunError, RunId, RunOutcome};

    #[test]
    fn a_session_that_goes_on_gets_the_messages_whose_turns_never_started() {
        let storage = Storage::open_in_memory().unwrap();
        let (space, thread_id) = storage.upsert_dev_space("demo", "", "").unwrap();
        let send = |role, text: &str| {
            let message = NewMessage {
                role,
                from_thread_id: None,
                step_outcome: None,
                delegated_by: None,
                source: None,
                posted_as: None,
                text,
            };
            let request = text.into();
            let sent = storage.enqueue(&space.id, "test", &request, &thread_id, message, text);
            sent.unwrap().ack.run_id
        };
        let end = |run_id: &RunId, outcome| {
            let error = (outcome == RunOutcome::Failed).then(|| RunError {
                code: "acp_unavailable".to_string(),
                message: "the sandbox did not start".to_string(),
            });
            storage
                .record_run_finished(&space.id, &thread_id, run_id, outcome, error)
                .unwrap();
        };
        let prompt = |current: &str| {
            maybe_handoff_prompt(
                Some(&storage),
                &space.id,
                &thread_id,
                Some("session"),
                current,
            )
        };

        // It answered this one before it failed, so its session has it.
        let answered = send(MessageRole::User, "answered");
        storage
            .record_assistant_message_created(&space.id, &thread_id, &answered, "a1", "On it.")
            .unwrap();
        end(&answered, RunOutcome::Failed);
        let result = send(MessageRole::Teammate, "The fix is ready.");
        assert_eq!(prompt("the result"), "the result");
        end(&result, RunOutcome::Failed);
        end(&send(MessageRole::User, "And now?"), RunOutcome::Failed);

        let last = send(MessageRole::User, "Hello?");
        assert_eq!(
            prompt("Hello?"),
            format!(
                "{MISSED_HEADER}teammate: The fix is ready.\n\nuser: And now?\n\nCurrent message:\nHello?"
            )
        );
        end(&last, RunOutcome::Succeeded);
        send(MessageRole::User, "Thanks");
        assert_eq!(prompt("Thanks"), "Thanks");
    }

    #[test]
    fn a_session_that_goes_on_does_not_get_a_message_again_whose_turn_used_a_tool() {
        let storage = Storage::open_in_memory().unwrap();
        let (space, thread_id) = storage.upsert_dev_space("demo", "", "").unwrap();
        let send = |text: &str| {
            let sent =
                storage.enqueue_send(&space.id, "test", &text.into(), &thread_id, text, text);
            sent.unwrap().ack.run_id
        };
        let run_id = send("Build it");
        let call = serde_json::json!({ "tool_call_id": "t1", "name": "bash", "input": {} });
        storage
            .record_simple_event(&space.id, &thread_id, Some(&run_id), "tool.started", &call)
            .unwrap();
        storage
            .record_run_finished(&space.id, &thread_id, &run_id, RunOutcome::Failed, None)
            .unwrap();
        send("And?");
        let session = Some("session");
        let prompt = maybe_handoff_prompt(Some(&storage), &space.id, &thread_id, session, "And?");
        assert_eq!(prompt, "And?");
    }
}
