//! The two actions of the GitHub extension that comes with Polvo, against a stand-in for
//! GitHub's API. Each test has repositories of its own.

mod support;

use std::future::pending;

use polvo::extensions::{
    ActionCall, ActionOutcome, ReceiveInput, run_action, run_receive, write_built_in,
};
use serde_json::{Value, json};
use support::fake_github::{ME, asked, fake_github, has, posted};

const COMMIT: &str = "ec26c3e57ca3a959ca5aad62de7213c562f8c821";

/// Runs an action as Polvo does, in a run that an event with this `data` started.
async fn run(
    action: &str,
    input: Value,
    data: Value,
    result: Option<&str>,
) -> Result<ActionOutcome, String> {
    fake_github();
    let tmp = tempfile::tempdir().unwrap();
    write_built_in(tmp.path()).unwrap();
    let call = ActionCall {
        input,
        event: json!({ "event": "github.check-finished", "data": data }),
        results: result
            .map(|text| ("explain".into(), text.into()))
            .into_iter()
            .collect(),
        settings: json!({}),
        credentials: [("token".to_string(), "made-up-token".to_string())].into(),
    };
    let name = format!("github.{action}").parse().unwrap();
    let ran = run_action(tmp.path(), true, &name, &call, || Ok(()), pending()).await;
    ran.map_err(|err| format!("{err:#}"))
}

fn done(outcome: Result<ActionOutcome, String>) -> Value {
    match outcome {
        Ok(ActionOutcome::Done(answer)) => answer,
        other => panic!("{other:?}"),
    }
}

fn skipped(outcome: Result<ActionOutcome, String>) -> String {
    match outcome {
        Ok(ActionOutcome::Skipped(why)) => why,
        other => panic!("{other:?}"),
    }
}

/// Pull request 2 of a repository: of the token's account, with these runs of GitHub Actions and
/// no comment. Gives the `data` of the event of its checks.
fn pull(repository: &str, author: u64, runs: Value) -> Value {
    fake_github();
    let at = format!("/repos/{repository}");
    has(
        &format!("{at}/pulls/2"),
        json!({
            "html_url": format!("https://github.com/{repository}/pull/2"), "title": "Update it",
            "body": "What and why.", "state": "open", "merged": false, "draft": true,
            "user": { "id": author, "login": "octobot" },
            "head": { "ref": "update", "sha": COMMIT },
        }),
    );
    let runs = json!({ "workflow_runs": runs });
    has(&format!("{at}/actions/runs?head_sha={COMMIT}"), runs);
    has(&format!("{at}/issues/2/comments"), json!([]));
    json!({ "repository": repository, "number": 2, "commit": COMMIT })
}

fn ci(id: u64, conclusion: Value) -> Value {
    json!({
        "id": id, "workflow_id": 1, "event": "pull_request", "name": "CI",
        "conclusion": conclusion, "html_url": format!("https://github.com/runs/{id}"),
    })
}

/// A run with one job that passed and one that failed in its second step.
fn failing(repository: &str, conclusion: Value) -> Value {
    has(
        &format!("/repos/{repository}/actions/runs/10/jobs"),
        json!({ "jobs": [
            { "name": "lint", "conclusion": "success", "html_url": "https://github.com/job/1" },
            { "name": "test", "conclusion": "failure", "html_url": "https://github.com/job/2",
              "steps": [{ "name": "Checkout", "conclusion": "success" },
                        { "name": "Run tests", "conclusion": "failure" }] },
        ] }),
    );
    json!([ci(10, conclusion)])
}

#[tokio::test]
async fn it_reads_a_pull_request_and_which_job_failed_with_its_log() {
    let runs = failing("octo/read", json!("failure"));
    pull("octo/read", ME, runs);
    let input = json!({ "repository": "octo/read", "number": 2 });
    let answer = done(run("read-pull-request", input, Value::Null, None).await);
    assert_eq!(
        answer,
        json!({
            "repository": "octo/read", "number": 2, "url": "https://github.com/octo/read/pull/2",
            "title": "Update it", "text": "What and why.", "state": "open", "draft": true,
            "author": "octobot", "own": true, "branch": "update", "commit": COMMIT,
            "checks": {
                "state": "failed", "failed_in_all": 1,
                "failed": [{ "check": "CI / test", "step": "Run tests",
                             "log": "https://github.com/job/2" }],
            },
        })
    );
    let asked = asked("octo/read");
    assert!(asked.iter().all(|one| one.starts_with("GET ")), "{asked:?}");
}

#[tokio::test]
async fn the_state_of_the_checks_follows_the_newest_run_of_each_workflow() {
    let state = async |repository: &str, runs: Value| {
        let data = pull(repository, ME, runs);
        has(
            &format!("/repos/{repository}/actions/runs/9/jobs"),
            json!({ "jobs": [] }),
        );
        let answer = done(run("read-pull-request", Value::Null, data, None).await);
        let checks = &answer["checks"];
        format!(
            "{} {}",
            checks["state"].as_str().unwrap(),
            checks["failed_in_all"]
        )
    };
    assert_eq!(state("octo/none", json!([])).await, "none 0");
    assert_eq!(
        state("octo/passed", json!([ci(9, json!("success"))])).await,
        "passed 0"
    );
    assert_eq!(
        state("octo/running", json!([ci(9, Value::Null)])).await,
        "running 0"
    );
    assert_eq!(
        state("octo/stopped", json!([ci(9, json!("cancelled"))])).await,
        "stopped 0"
    );
    // A workflow file that cannot be read has no job: the run itself failed.
    assert_eq!(
        state("octo/broken", json!([ci(9, json!("startup_failure"))])).await,
        "failed 1"
    );
    // A job failed, and the rest of its run goes on.
    let runs = failing("octo/early", Value::Null);
    assert_eq!(state("octo/early", runs).await, "failed 1");
    // It failed first and then ran again.
    let runs = json!([ci(9, json!("success")), ci(8, json!("failure"))]);
    assert_eq!(state("octo/again", runs).await, "passed 0");
}

/// The condition of the example workflow: each of these ends the run before an agent works.
#[tokio::test]
async fn only_an_unreported_failure_of_an_own_pull_request_goes_on() {
    let read = async |data: Value| {
        let input = json!({ "only_unreported_failure": true });
        run("read-pull-request", input, data, None).await
    };
    let data = pull(
        "octo/other",
        ME + 1,
        failing("octo/other", json!("failure")),
    );
    assert!(skipped(read(data).await).contains("not of the agent's own account"));

    let data = pull("octo/fine", ME, json!([ci(9, json!("success"))]));
    assert!(skipped(read(data).await).contains("no job of GitHub Actions failed"));

    let mut data = pull("octo/newer", ME, failing("octo/newer", json!("failure")));
    data["commit"] = json!("an-older-commit");
    assert!(skipped(read(data).await).contains("newer commit"));

    let data = pull("octo/closed", ME, failing("octo/closed", json!("failure")));
    let closed = json!({
        "state": "closed", "user": { "id": ME }, "head": { "sha": COMMIT }, "body": null,
    });
    has("/repos/octo/closed/pulls/2", closed);
    assert!(skipped(read(data).await).contains("closed"));

    // Someone else writes the marker, and the account itself writes without it.
    let data = pull("octo/mine", ME, failing("octo/mine", json!("failure")));
    let marker = format!("<!-- polvo:github.comment {COMMIT} -->");
    let others = json!([
        { "user": { "id": ME + 1 }, "body": format!("Hi\n\n{marker}") },
        { "user": null, "body": marker },
        { "user": { "id": ME }, "body": "On it.\n\n<!-- polvo:github.comment -->" },
        { "user": { "id": ME }, "body": null },
    ]);
    has("/repos/octo/mine/issues/2/comments", others);
    assert_eq!(done(read(data.clone()).await)["checks"]["state"], "failed");

    // Its own report is on the second page.
    let mut many = vec![json!({ "user": { "id": 1 }, "body": "Hi" }); 120];
    many.push(json!({ "user": { "id": ME }, "body": format!("It broke.\n\n{marker}\n") }));
    has("/repos/octo/mine/issues/2/comments", json!(many));
    assert!(skipped(read(data).await).contains("commented on the failure"));
}

#[tokio::test]
async fn a_report_is_posted_once_for_each_commit() {
    let mut data = pull("octo/once", ME, json!([]));
    let input = json!({ "result": "explain", "once_per_commit": true });
    let report =
        async |data: &Value| run("comment", input.clone(), data.clone(), Some("It broke.\n")).await;
    let answer = done(report(&data).await);
    assert_eq!(
        answer,
        json!({ "ok": true, "url": "https://github.com/comment/0" })
    );
    assert!(skipped(report(&data).await).contains("on this commit already"));
    data["commit"] = json!("the-next-commit");
    done(report(&data).await);
    assert_eq!(
        posted("octo/once"),
        [COMMIT, "the-next-commit"]
            .map(|commit| format!("It broke.\n\n<!-- polvo:github.comment {commit} -->"))
    );

    // Without an event the commit is the last one of the pull request.
    let input = json!({
        "repository": "octo/once", "number": 2, "text": "Again", "once_per_commit": true,
    });
    let again = run("comment", input, Value::Null, None).await;
    assert!(skipped(again).contains("on this commit already"));
}

/// A comment that the action posted comes back from GitHub, and starts nothing.
#[tokio::test]
async fn what_the_action_posts_is_dropped_when_it_comes_back() {
    let data = pull("octo/back", ME, json!([]));
    for once in [false, true] {
        let input = json!({ "text": "Done.", "once_per_commit": once });
        done(run("comment", input, data.clone(), None).await);
    }
    let tmp = tempfile::tempdir().unwrap();
    write_built_in(tmp.path()).unwrap();
    let back = async |text: &str| {
        let example = include_str!("fixtures/github/issue_comment.created.json");
        let mut body: Value = serde_json::from_str(example).unwrap();
        body["comment"]["body"] = json!(text);
        let body = body.to_string();
        let input = ReceiveInput {
            body,
            ..ReceiveInput::default()
        };
        let github = "github".parse().unwrap();
        run_receive(tmp.path(), &github, &input).await.unwrap()
    };
    let comments = posted("octo/back");
    assert_eq!(comments.len(), 2);
    for comment in comments {
        assert_eq!(back(&comment).await, None);
        assert_eq!(back(&comment.replace('\n', "\r\n")).await, None);
        // A person who quotes it, or writes below it, is heard.
        let quoted = format!("> {}\n\nWhy?", comment.replace('\n', "\n> "));
        assert!(back(&quoted).await.is_some());
        assert!(back(&comment.replace('\n', "\n> ")).await.is_some());
        assert!(back(&format!("{comment}\nWhy?")).await.is_some());
    }
}

#[tokio::test]
async fn nothing_is_posted_without_a_text_or_a_place() {
    let data = pull("octo/quiet", ME, json!([]));
    for (input, result) in [
        (json!({ "text": " \n" }), None),
        (json!({ "result": "explain" }), Some("")),
        (Value::Null, None),
    ] {
        let why = skipped(run("comment", input, data.clone(), result).await);
        assert_eq!(why, "there is no text to post");
    }
    let refused =
        async |input: Value, data: Value| run("comment", input, data, None).await.unwrap_err();
    for input in [
        json!({ "text": "Hi" }),
        json!({ "text": "Hi", "number": 2 }),
        json!({ "text": "Hi", "repository": "octo/quiet", "number": 0 }),
        json!({ "text": "Hi", "repository": "octo/..", "number": 2 }),
        json!({ "text": "Hi", "repository": "octo/quiet/issues", "number": 2 }),
    ] {
        let why = refused(input.clone(), Value::Null).await;
        assert!(why.contains("Which one?"), "{input} {why}");
    }
    let why = refused(json!({ "text": "a".repeat(65_001) }), data).await;
    assert!(why.contains("Nothing was posted"), "{why}");
    assert!(posted("octo/quiet").is_empty());
}

#[tokio::test]
async fn a_refusal_says_what_the_owner_can_do_and_an_unsure_post_says_so() {
    let error = async |action: &str, repository: &str| {
        let input = json!({ "repository": repository, "number": 2, "text": "Hi" });
        run(action, input, Value::Null, None).await.unwrap_err()
    };
    for (code, hint) in [
        ("401", "not valid, or it expired"),
        (
            "403",
            "needs Pull requests (read and write) and Actions (read)",
        ),
        ("404", "not for this repository"),
        ("429", "Wait before"),
    ] {
        let why = error("read-pull-request", &format!("http/{code}")).await;
        assert!(
            why.contains(&format!("HTTP {code}, Made up.")) && why.contains(hint),
            "{why}"
        );
    }
    let why = error("comment", "octo/gone").await;
    assert!(why.contains("may be posted"), "{why}");
    assert_eq!(posted("octo/gone").len(), 1, "nothing is tried again");
}
