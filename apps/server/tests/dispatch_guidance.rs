mod support;

use polvo::runtime::{TurnRequest, scripted_reply_text};
use support::Fixture;

#[tokio::test]
async fn the_main_agent_of_a_new_space_starts_work_without_asking_first() {
    let fx = Fixture::new(0);
    fx.add_agent("ben", "Ben");
    for (agent, dispatches) in [("polvo", true), ("ben", false)] {
        let request = TurnRequest {
            space_id: fx.space_id.clone(),
            agent_id: agent.into(),
            ..Default::default()
        };
        let turn = fx.live_runtime().prepare_turn(&request).await;
        let prompt = turn.unwrap().system_prompt;
        assert_eq!(
            prompt.contains("Give work to a teammate with delegate_task"),
            dispatches
        );
        assert_eq!(
            prompt.contains("Run a workflow only when the owner asks for a saved one"),
            dispatches
        );
        assert!(!prompt.to_lowercase().contains("confirm"), "{prompt}");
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

    let child =
        scripted_reply_text("Build the page\n\nThis is an independent delegated conversation.");
    assert!(child.starts_with("Acknowledged:"));
}
