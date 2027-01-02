//! The `receive.py` of the GitHub extension that comes with Polvo, through `run_receive`. The
//! bodies in `fixtures/github` are GitHub's own examples, from `payload-examples/api.github.com`
//! of <https://github.com/octokit/webhooks> (MIT). The stand-in for the sandbox runs it on the
//! host, so the tests need `python3`.

use polvo::extensions::{ReceiveInput, ReceivedEvent, run_receive, write_built_in};
use serde_json::{Value, json};

const CHECK: &str = include_str!("fixtures/github/check_suite.completed.json");
const REVIEW: &str = include_str!("fixtures/github/pull_request.review_requested.json");
const COMMENT: &str = include_str!("fixtures/github/issue_comment.created.json");
const PING: &str = include_str!("fixtures/github/ping.json");

/// An example with the values at these JSON pointers replaced.
fn with(example: &str, changes: &[(&str, Value)]) -> String {
    let mut body: Value = serde_json::from_str(example).unwrap();
    for (pointer, value) in changes {
        let (parent, key) = pointer.rsplit_once('/').unwrap();
        body.pointer_mut(parent).unwrap()[key] = value.clone();
    }
    body.to_string()
}

/// What Polvo makes of a body, or what the settings page says when it cannot be read.
async fn receive(body: &str) -> Result<Option<ReceivedEvent>, String> {
    let sandbox = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/fake_action_sandbox.sh"
    );
    // SAFETY: every test of this process sets the same value.
    unsafe { std::env::set_var("POLVO_SANDBOX_COMMAND", sandbox) };
    let tmp = tempfile::tempdir().unwrap();
    write_built_in(tmp.path()).unwrap();
    let input = ReceiveInput {
        body: body.into(),
        ..ReceiveInput::default()
    };
    run_receive(tmp.path(), &"github".parse().unwrap(), &input)
        .await
        .map_err(|err| err.to_string())
}

async fn received(body: &str) -> Option<ReceivedEvent> {
    receive(body).await.unwrap()
}

#[tokio::test]
async fn a_finished_check_is_an_event_of_its_pull_request() {
    assert_eq!(
        received(CHECK).await.unwrap(),
        ReceivedEvent {
            event: "github.check-finished".parse().unwrap(),
            id: "check-finished:118578147:2019-05-15T15:21:14Z".into(),
            conversation: "186853002#2".into(),
            from: "21031067".into(),
            text: "The checks of octocoders-linter finished on pull request #2 of \
                   Codertocat/Hello-World: success.\n\
                   Sender: Codertocat\n\
                   Commit: ec26c3e57ca3a959ca5aad62de7213c562f8c821\n\
                   https://github.com/Codertocat/Hello-World/pull/2"
                .into(),
            data: json!({
                "repository": "Codertocat/Hello-World", "number": 2,
                "commit": "ec26c3e57ca3a959ca5aad62de7213c562f8c821",
            }),
            restricted: true,
        }
    );

    // GitHub names `ghost` when nobody did it.
    let ghost = json!({ "login": "ghost", "id": 10137, "type": "User" });
    let failed = with(
        CHECK,
        &[
            ("/sender", ghost),
            ("/check_suite/conclusion", json!("failure")),
        ],
    );
    let failed = received(&failed).await.unwrap();
    assert_eq!(failed.from, "10137");
    assert!(failed.text.contains("Codertocat/Hello-World: failure.\n"));
}

#[tokio::test]
async fn checks_that_run_again_are_another_event_of_the_same_conversation() {
    let first = received(CHECK).await.unwrap();
    let later = ("/check_suite/updated_at", json!("2019-05-15T16:00:00Z"));
    let again = received(&with(CHECK, &[later])).await.unwrap();
    assert_ne!(again.id, first.id);
    assert_eq!(again.conversation, first.conversation);
}

#[tokio::test]
async fn a_finished_check_without_a_pull_request_of_this_repository_is_dropped() {
    for (why, change) in [
        (
            "none, as for a fork or a push to main",
            ("/check_suite/pull_requests", json!([])),
        ),
        (
            "from a fork",
            ("/check_suite/pull_requests/0/head/repo/id", json!(1)),
        ),
        (
            "to another repository",
            ("/check_suite/pull_requests/0/base/repo/id", json!(1)),
        ),
    ] {
        assert_eq!(received(&with(CHECK, &[change])).await, None, "{why}");
    }

    // One whose repository is gone does not hide a good one beside it.
    let mut body: Value = serde_json::from_str(CHECK).unwrap();
    let pulls = body["check_suite"]["pull_requests"].as_array_mut().unwrap();
    let mut gone = pulls[0].clone();
    gone["head"]["repo"] = Value::Null;
    pulls.insert(0, gone);
    assert!(received(&body.to_string()).await.is_some());
}

#[tokio::test]
async fn a_request_for_a_review_is_an_event() {
    let event = received(REVIEW).await.unwrap();
    assert_eq!(
        event,
        ReceivedEvent {
            event: "github.review-requested".parse().unwrap(),
            id: "review-requested:279147437:5346:2019-05-15T15:20:33Z".into(),
            conversation: "186853002#2".into(),
            from: "21031067".into(),
            text: "Codertocat asks octocat to review pull request #2 of Codertocat/Hello-World: \
                   Update the README with new information.\n\
                   https://github.com/Codertocat/Hello-World/pull/2"
                .into(),
            data: json!({ "repository": "Codertocat/Hello-World", "number": 2 }),
            restricted: true,
        }
    );

    // A team is asked in another key.
    let mut team: Value = serde_json::from_str(REVIEW).unwrap();
    team.as_object_mut().unwrap().remove("requested_reviewer");
    team["requested_team"] = json!({ "id": 7, "name": "Justice League" });
    let team = received(&team.to_string()).await.unwrap();
    assert!(team.text.starts_with("Codertocat asks Justice League to"));
    assert_ne!(team.id, event.id);
}

#[tokio::test]
async fn a_comment_is_an_event_of_its_issue_or_pull_request() {
    assert_eq!(
        received(COMMENT).await.unwrap(),
        ReceivedEvent {
            event: "github.comment".parse().unwrap(),
            id: "comment:492700400".into(),
            conversation: "186853002#1".into(),
            from: "21031067".into(),
            text: "Codertocat commented on issue #1 of Codertocat/Hello-World:\n\
                   https://github.com/Codertocat/Hello-World/issues/1#issuecomment-492700400\n\n\
                   You are totally right! I'll get this fixed right away."
                .into(),
            data: json!({ "repository": "Codertocat/Hello-World", "number": 1 }),
            restricted: true,
        }
    );

    // GitHub sends a comment on a pull request as one on an issue with this key.
    let on_pull = with(
        COMMENT,
        &[
            ("/issue/number", json!(2)),
            ("/issue/pull_request", json!({ "url": "…/pulls/2" })),
        ],
    );
    let on_pull = received(&on_pull).await.unwrap();
    assert!(on_pull.text.contains(" on pull request #2 of "));
    let check = received(CHECK).await.unwrap();
    assert_eq!(on_pull.conversation, check.conversation);
}

/// The account of an agent can be the owner of the repository, and no body says that it is an
/// agent's. So "Open to everyone" must not let its comment start the next answer.
#[tokio::test]
async fn every_event_needs_the_allowlist_whoever_sends_it() {
    for (example, written) in [(COMMENT, "/comment"), (REVIEW, "/pull_request")] {
        for name in ["OWNER", "MEMBER", "COLLABORATOR", "NONE"] {
            let association = format!("{written}/author_association");
            let event = received(&with(example, &[(&association, json!(name))])).await;
            assert!(event.unwrap().restricted, "{written} {name}");
        }
    }
}

#[tokio::test]
async fn a_long_comment_is_cut_and_says_so() {
    const CUT: &str = "\n\n(The comment was longer. Polvo cut the rest.)";
    // Four bytes, what JSON writes as six, and half of a surrogate pair.
    for unit in ["🐙", "\u{1}", "\\ud83d"] {
        let sent = with(COMMENT, &[("/comment/body", json!("UNIT"))]);
        let sent = sent.replace("UNIT", &unit.repeat(20_000).replace('\u{1}', "\\u0001"));
        let text = received(&sent).await.unwrap().text;
        assert!(text.ends_with(CUT), "{unit:?}");
        assert!(text.chars().count() < 8_300, "{unit:?}");
    }
    let fits = "好".repeat(8_000);
    let sent = with(COMMENT, &[("/comment/body", json!(fits))]);
    let text = received(&sent).await.unwrap().text;
    assert!(text.ends_with(&format!("\n\n{fits}")));
}

/// Strangers write titles, comments and the names of apps and teams, and can put characters into them
/// that nobody sees on GitHub. What people see stays as it is.
#[tokio::test]
async fn an_event_has_no_invisible_characters() {
    // The first ones go. Each of the others parts words, as a space does.
    let gone = "\u{e0101}\u{fe00}\u{fe0f}\u{34f}\u{115f}\u{3164}\u{ffa0}\u{180b}\u{2800}";
    let space = "\u{e0041}\u{200b}\u{2066}\u{202e}\u{1b}\u{0}";
    let line = json!(format!("Crème{gone}{space}\n中文 🎉"));

    let check = with(CHECK, &[("/check_suite/app/name", line.clone())]);
    let check = received(&check).await.unwrap().text;
    assert!(check.starts_with("The checks of Crème 中文 🎉 finished on "));

    let title = with(REVIEW, &[("/pull_request/title", line.clone())]);
    let title = received(&title).await.unwrap().text;
    assert!(title.contains("Codertocat/Hello-World: Crème 中文 🎉\nhttps://"));

    let mut team: Value = serde_json::from_str(REVIEW).unwrap();
    team.as_object_mut().unwrap().remove("requested_reviewer");
    team["requested_team"] = json!({ "id": 7, "name": line });
    let team = received(&team.to_string()).await.unwrap().text;
    assert!(team.starts_with("Codertocat asks Crème 中文 🎉 to review "));

    // Lines and tabs of a comment stay. Only what is left counts for its length.
    let said = format!(
        "{}# Why\r\n\r\n- é{gone}: 中文 🎉\n\n\tcode  here",
        gone.repeat(1_000)
    );
    let comment = with(COMMENT, &[("/comment/body", json!(said))]);
    let comment = received(&comment).await.unwrap().text;
    assert!(comment.ends_with("-492700400\n\n# Why\n\n- é: 中文 🎉\n\n\tcode  here"));
}

#[tokio::test]
async fn a_word_with_an_invisible_joiner_or_hyphen_stays_one_word() {
    // Persian and Sinhala words, an English one with a soft hyphen, and a family of three emoji.
    let said = "می\u{200c}روم ශ්\u{200d}රී co\u{ad}operate 👨\u{200d}👩\u{200d}👧";
    let comment = with(COMMENT, &[("/comment/body", json!(said))]);
    let comment = received(&comment).await.unwrap().text;
    assert!(
        comment.ends_with("\n\nمیروم ශ්රී cooperate 👨👩👧"),
        "{comment}"
    );
}

#[tokio::test]
async fn a_ping_and_every_other_kind_and_action_are_dropped() {
    assert_eq!(received(PING).await, None);
    assert_eq!(received(r#"{ "ref": "refs/heads/main" }"#).await, None);
    for (example, action) in [
        (CHECK, "requested"),
        (REVIEW, "opened"),
        (REVIEW, "ready_for_review"),
        (REVIEW, "review_request_removed"),
        // A review (`pull_request_review`) has a pull request too.
        (REVIEW, "submitted"),
        (COMMENT, "edited"),
        (COMMENT, "deleted"),
    ] {
        let body = with(example, &[("/action", json!(action))]);
        assert_eq!(received(&body).await, None, "{action}");
    }

    // A comment on a line of code has the pull request and no issue.
    let mut on_line: Value = serde_json::from_str(COMMENT).unwrap();
    let issue = on_line.as_object_mut().unwrap().remove("issue").unwrap();
    on_line["pull_request"] = issue;
    assert_eq!(received(&on_line.to_string()).await, None);
}

#[tokio::test]
async fn a_body_of_a_known_kind_with_a_part_missing_is_an_error() {
    let broken = with(COMMENT, &[("/comment", Value::Null)]);
    let error = receive(&broken).await.unwrap_err();
    assert!(error.contains("not as GitHub describes it"), "{error}");

    // The allowlist holds ids: nothing else may become one.
    for id in [
        Value::Null,
        json!(true),
        json!(1.5),
        json!([1]),
        json!("21031067"),
    ] {
        let error = receive(&with(COMMENT, &[("/sender/id", id.clone())])).await;
        let error = error.unwrap_err();
        assert!(
            error.contains("the id of the sender is no number"),
            "{id} {error}"
        );
    }
}

/// GitHub's form for a webhook starts with this content type.
#[tokio::test]
async fn a_body_sent_as_a_form_is_an_error_that_says_what_to_change() {
    let error = receive("payload=%7B%7D").await.unwrap_err();
    assert!(error.contains("to application/json"), "{error}");
}
