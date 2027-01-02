//! The `receive.py` of the GitHub extension that comes with Polvo, by stdin. The bodies in
//! `fixtures/github` are GitHub's own examples, from `payload-examples/api.github.com` of
//! <https://github.com/octokit/webhooks> (MIT). The tests need `python3`.

use std::io::Write;
use std::process::{Command, Stdio};

use polvo::extensions::ReceivedEvent;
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

/// What `receive.py` answers, or what it says when it fails.
fn receive(headers: Value, body: &str) -> Result<Option<ReceivedEvent>, String> {
    let mut program = Command::new("python3")
        .arg("receive.py")
        .current_dir(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../extensions/github"
        ))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let request = json!({ "headers": headers, "body": body }).to_string();
    let mut stdin = program.stdin.take().unwrap();
    stdin.write_all(request.as_bytes()).unwrap();
    drop(stdin);
    let output = program.wait_with_output().unwrap();
    if !output.status.success() {
        return Err(String::from_utf8(output.stderr).unwrap());
    }
    assert!(output.stdout.len() <= 64 * 1024, "{}", output.stdout.len());
    let event: Option<ReceivedEvent> = serde_json::from_slice(&output.stdout).unwrap();
    Ok(event.map(|event| event.bounded().unwrap()))
}

fn received(kind: &str, body: &str) -> Option<ReceivedEvent> {
    receive(json!({ "x-github-event": kind }), body).unwrap()
}

#[test]
fn a_finished_check_is_an_event_of_its_pull_request_and_always_restricted() {
    assert_eq!(
        received("check_suite", CHECK).unwrap(),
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
            data: json!({ "repository": "Codertocat/Hello-World", "number": 2 }),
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
    let failed = received("check_suite", &failed).unwrap();
    assert_eq!(failed.from, "10137");
    assert!(failed.text.contains("Codertocat/Hello-World: failure.\n"));
    assert!(failed.restricted);
}

#[test]
fn checks_that_run_again_are_another_event_of_the_same_conversation() {
    let first = received("check_suite", CHECK).unwrap();
    let later = ("/check_suite/updated_at", json!("2019-05-15T16:00:00Z"));
    let again = received("check_suite", &with(CHECK, &[later])).unwrap();
    assert_ne!(again.id, first.id);
    assert_eq!(again.conversation, first.conversation);
}

#[test]
fn a_finished_check_without_a_pull_request_of_this_repository_is_dropped() {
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
        assert_eq!(
            received("check_suite", &with(CHECK, &[change])),
            None,
            "{why}"
        );
    }
}

#[test]
fn a_request_for_a_review_is_an_event() {
    let event = received("pull_request", REVIEW).unwrap();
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
            restricted: false,
        }
    );

    // A team is asked in another key.
    let mut team: Value = serde_json::from_str(REVIEW).unwrap();
    team.as_object_mut().unwrap().remove("requested_reviewer");
    team["requested_team"] = json!({ "id": 7, "name": "Justice League" });
    let team = received("pull_request", &team.to_string()).unwrap();
    assert!(team.text.starts_with("Codertocat asks Justice League to"));
    assert_ne!(team.id, event.id);
}

#[test]
fn a_comment_is_an_event_of_its_issue_or_pull_request() {
    assert_eq!(
        received("issue_comment", COMMENT).unwrap(),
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
            restricted: false,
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
    let on_pull = received("issue_comment", &on_pull).unwrap();
    assert!(on_pull.text.contains(" on pull request #2 of "));
    let check = received("check_suite", CHECK).unwrap();
    assert_eq!(on_pull.conversation, check.conversation);
}

#[test]
fn only_an_author_that_github_calls_a_collaborator_is_not_restricted() {
    for (kind, example, written) in [
        ("issue_comment", COMMENT, "/comment"),
        ("pull_request", REVIEW, "/pull_request"),
    ] {
        let association = format!("{written}/author_association");
        let is_restricted = |changes: &[(&str, Value)]| {
            let event = received(kind, &with(example, changes)).unwrap();
            event.restricted
        };
        for name in ["OWNER", "MEMBER", "COLLABORATOR"] {
            assert!(!is_restricted(&[(&association, json!(name))]), "{name}");
        }
        for name in [
            "CONTRIBUTOR",
            "FIRST_TIMER",
            "FIRST_TIME_CONTRIBUTOR",
            "MANNEQUIN",
            "NONE",
            "A_NEW_ONE",
        ] {
            assert!(is_restricted(&[(&association, json!(name))]), "{name}");
        }
        // Of a sender who did not write it, the body says nothing.
        let other = json!({ "login": "octocat", "id": 5346, "type": "User" });
        assert!(is_restricted(&[("/sender", other)]), "{kind}");
    }
}

#[test]
fn a_long_comment_is_cut_and_says_so() {
    const CUT: &str = "\n\n(The comment was longer. Polvo cut the rest.)";
    // Four bytes, what JSON writes as six, and half of a surrogate pair.
    for unit in ["🐙", "\u{1}", "\\ud83d"] {
        let sent = with(COMMENT, &[("/comment/body", json!("UNIT"))]);
        let sent = sent.replace("UNIT", &unit.repeat(20_000).replace('\u{1}', "\\u0001"));
        let text = received("issue_comment", &sent).unwrap().text;
        assert!(text.ends_with(CUT), "{unit:?}");
        assert!(text.chars().count() < 8_300, "{unit:?}");
    }
    let fits = "好".repeat(8_000);
    let sent = with(COMMENT, &[("/comment/body", json!(fits))]);
    let text = received("issue_comment", &sent).unwrap().text;
    assert!(text.ends_with(&format!("\n\n{fits}")));
}

#[test]
fn a_ping_and_every_other_kind_and_action_are_dropped() {
    assert_eq!(received("ping", PING), None);
    assert_eq!(received("push", r#"{ "ref": "refs/heads/main" }"#), None);
    for (kind, example, action) in [
        ("check_suite", CHECK, "requested"),
        ("pull_request", REVIEW, "opened"),
        ("pull_request", REVIEW, "review_request_removed"),
        ("issue_comment", COMMENT, "edited"),
        ("issue_comment", COMMENT, "deleted"),
    ] {
        let body = with(example, &[("/action", json!(action))]);
        assert_eq!(received(kind, &body), None, "{kind} {action}");
    }
}

/// The header is not signed, so it cannot make one kind into another.
#[test]
fn a_body_that_does_not_fit_the_kind_in_the_header_is_an_error() {
    let examples = [
        ("check_suite", CHECK),
        ("pull_request", REVIEW),
        ("issue_comment", COMMENT),
        ("ping", PING),
    ];
    for (kind, _) in &examples[..3] {
        for (of, body) in examples {
            if of != *kind {
                let error = receive(json!({ "x-github-event": kind }), body).unwrap_err();
                let says = format!("The body does not fit the kind {kind}: ");
                assert!(error.starts_with(&says), "{kind} with {of}: {error}");
            }
        }
    }
    for body in ["[]", "null", r#"{ "action": "created", "comment": null }"#] {
        assert!(
            receive(json!({ "x-github-event": "issue_comment" }), body).is_err(),
            "{body}"
        );
    }
    let error = receive(json!({}), COMMENT).unwrap_err();
    assert!(error.contains("x-github-event is missing"), "{error}");
}

/// GitHub's form for a webhook starts with this content type.
#[test]
fn a_body_sent_as_a_form_is_an_error_that_says_what_to_change() {
    let error = receive(json!({ "x-github-event": "ping" }), "payload=%7B%7D").unwrap_err();
    assert!(error.contains("to application/json"), "{error}");
}
