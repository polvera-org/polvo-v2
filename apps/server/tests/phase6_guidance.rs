use polvo::runtime::live::compose_space_system_prompt;
use polvo::runtime::scripted_reply_text;

#[test]
fn main_agent_prompt_asks_to_confirm_before_dispatch() {
    let prompt = compose_space_system_prompt("Stay useful.", "Prefers concise reports.", true);
    assert!(prompt.contains("ask the user to confirm before dispatch"));
    assert!(prompt.contains("just do it"));
    assert!(prompt.contains("Answer simple questions directly"));
}

#[test]
fn worker_prompt_does_not_include_dispatch_confirmation_guidance() {
    let prompt = compose_space_system_prompt("Stay useful.", "", false);
    assert!(!prompt.contains("confirm before dispatch"));
}

#[test]
fn scripted_runtime_asks_before_consequential_work_and_honors_just_do_it() {
    let question = scripted_reply_text("Build a launch page for Atlas");
    assert!(question.contains("what outcome should this produce"));
    assert!(!question.starts_with("Acknowledged:"));

    let dispatch = scripted_reply_text("just do it: Build a launch page for Atlas");
    assert_eq!(
        dispatch,
        "Dispatching now: just do it: Build a launch page for Atlas. Scripted reply complete."
    );

    let simple = scripted_reply_text("First live turn");
    assert_eq!(
        simple,
        "Acknowledged: First live turn. Scripted reply complete."
    );

    let child = scripted_reply_text(
        "You are starting an independent delegated conversation.\n\nTask `build`: Build page\n",
    );
    assert!(child.starts_with("Acknowledged:"));
}
