use polvo::runtime::prompt::compose_space_system_prompt;
use polvo::runtime::scripted_reply_text;

#[test]
fn only_the_main_agent_is_told_how_to_give_work_to_others() {
    for is_main_agent in [true, false] {
        let prompt = compose_space_system_prompt("Stay useful.", "", is_main_agent);
        assert_eq!(prompt.contains("Dispatch work with"), is_main_agent);
        assert!(!prompt.contains("ask the user to confirm"), "{prompt}");
    }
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
        "Task `build`: Build page\n\nThis is an independent delegated conversation.",
    );
    assert!(child.starts_with("Acknowledged:"));
}
