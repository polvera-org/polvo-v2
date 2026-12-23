//! Wiki search with qmd, in a stand-in for the sandbox that runs a fake qmd.

mod support;

use std::path::PathBuf;
use std::time::Duration;

use http::StatusCode;
use polvo::types::{SpaceId, WikiSearchBackend, WikiSearchResponse, WikiSearchState};
use polvo::wiki::WikiIndexManager;
use serde_json::Value;
use support::{Server, wait_until};
use tempfile::TempDir;

fn fake_sandbox() {
    let fixture = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/fake_qmd_sandbox.py"
    );
    // SAFETY: every test of this process sets the same value.
    unsafe { std::env::set_var("POLVO_SANDBOX_COMMAND", fixture) };
}

/// A space's wiki with two notes, and a manager whose Polvo has qmd.
struct Wiki {
    mgr: WikiIndexManager,
    dir: PathBuf,
    space: SpaceId,
}

impl Wiki {
    fn search(&self, query: &str) -> WikiSearchResponse {
        self.mgr.search(&self.space, &self.dir, query, 5).unwrap()
    }

    fn reindex(&self) {
        self.mgr.reindex_space(&self.space, &self.dir).unwrap();
    }

    async fn wait_for_qmd(&self, query: &str, path: &str) {
        wait_until(Duration::from_secs(10), || {
            let res = self.search(query);
            res.backend == WikiSearchBackend::Qmd && res.hits.iter().any(|hit| hit.path == path)
        })
        .await;
    }
}

fn qmd_folder() -> String {
    format!("vendors/qmd-linux-{}/2.9.0", polvo::vendor::linux_arch())
}

fn wiki_with_qmd(tmp: &TempDir, space: &str) -> Wiki {
    fake_sandbox();
    let data_dir = tmp.path().join("data");
    let wiki = tmp.path().join("wiki");
    std::fs::create_dir_all(&wiki).unwrap();
    std::fs::create_dir_all(data_dir.join(qmd_folder())).unwrap();
    std::fs::write(
        wiki.join("rollback.md"),
        "# Rollback\n\nRun the redeploy script with the last good tag.\n",
    )
    .unwrap();
    std::fs::write(
        wiki.join("kitchen.md"),
        "# Kitchen\n\nClean the fridge on Fridays.\n",
    )
    .unwrap();
    Wiki {
        mgr: WikiIndexManager::new(data_dir),
        dir: wiki,
        space: space.into(),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn search_without_qmd_uses_full_text_and_says_so() {
    let server = Server::new(0);
    let (status, setup) = server.http("GET", "/api/v1/wiki-search", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(setup["state"], "not_installed");
    assert!(setup["download_bytes"].as_u64().unwrap() > 0);

    let tmp = TempDir::new().unwrap();
    let wiki = tmp.path().join("wiki");
    std::fs::create_dir_all(&wiki).unwrap();
    std::fs::write(
        wiki.join("rollback.md"),
        "# Rollback\n\nRedeploy the last good tag.\n",
    )
    .unwrap();
    let wiki = Wiki {
        mgr: WikiIndexManager::new(tmp.path().join("data")),
        dir: wiki,
        space: "space_plain".into(),
    };
    wiki.reindex();

    // Any word may match: "undo" is in no note, "redeploy" is.
    let res = wiki.search("undo redeploy");
    assert_eq!(res.backend, WikiSearchBackend::SqliteFts);
    assert_eq!(res.status, WikiSearchState::NotInstalled);
    assert_eq!(res.hits[0].path, "wiki/rollback.md");
}

#[tokio::test(flavor = "multi_thread")]
async fn install_shows_its_steps_then_qmd_is_ready() {
    fake_sandbox();
    let server = Server::new(0);
    let (_, setup) = server
        .http("POST", "/api/v1/wiki-search/install", None)
        .await;
    assert_eq!(setup["state"], "installing");

    let mut steps = Vec::new();
    let mut last = Value::Null;
    for _ in 0..100 {
        let (_, setup) = server.http("GET", "/api/v1/wiki-search", None).await;
        if let Some(step) = setup["step"].as_str()
            && steps.last().map(String::as_str) != Some(step)
        {
            steps.push(step.to_string());
        }
        last = setup;
        if last["state"] != "installing" {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(last["state"], "ready", "{last}");
    steps.retain(|s| s.starts_with("Step"));
    assert_eq!(
        steps,
        [
            "Step 1 of 2: installing qmd",
            "Step 2 of 2: downloading the search model",
        ]
    );
    assert!(server.services.data_dir.join(qmd_folder()).is_dir());
}

#[tokio::test(flavor = "multi_thread")]
async fn qmd_answers_the_first_search_and_finds_a_new_note_after_reindex() {
    let tmp = TempDir::new().unwrap();
    let wiki = wiki_with_qmd(&tmp, "space_new_note");
    wiki.reindex();

    // The first search waits for qmd to start, and qmd answers it.
    let first = wiki.search("redeploy");
    assert_eq!(first.backend, WikiSearchBackend::Qmd);
    assert_eq!(first.hits[0].path, "wiki/rollback.md");

    let res = wiki.search("\"redeploy -script");
    assert_eq!(res.status, WikiSearchState::Ready);
    assert_eq!(res.hits[0].title, "Rollback");
    assert_eq!(
        res.hits[0].snippet,
        "Run the redeploy script with the last good tag."
    );

    // A turn ends with a new note: the reindex it runs reaches qmd.
    let note = "# On-call\n\nPage the escalation rota.\n";
    std::fs::write(wiki.dir.join("on-call.md"), note).unwrap();
    wiki.reindex();
    wiki.wait_for_qmd("escalation", "wiki/on-call.md").await;
}

/// Nobody tells Polvo of a pull, an edit in another program or the shell of an agent.
#[tokio::test(flavor = "multi_thread")]
async fn a_search_never_answers_from_notes_as_they_were() {
    let tmp = TempDir::new().unwrap();
    let wiki = wiki_with_qmd(&tmp, "space_changed_outside");
    wiki.wait_for_qmd("redeploy", "wiki/rollback.md").await;

    std::fs::remove_file(wiki.dir.join("rollback.md")).unwrap();
    let note = "# Roll forward\n\nRun the redeploy script with the next tag.\n";
    std::fs::write(wiki.dir.join("forward.md"), note).unwrap();
    // The first search after it is answered by full-text search, and a later one by qmd.
    for _ in 0..50 {
        let res = wiki.search("redeploy");
        let paths: Vec<_> = res.hits.iter().map(|hit| hit.path.as_str()).collect();
        assert_eq!(paths, ["wiki/forward.md"], "{:?}", res.backend);
        if res.backend == WikiSearchBackend::Qmd {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("qmd did not answer again");
}

#[tokio::test(flavor = "multi_thread")]
async fn full_text_answers_while_qmd_starts_slowly() {
    let tmp = TempDir::new().unwrap();
    let wiki = wiki_with_qmd(&tmp, "space_slow");
    std::fs::write(wiki.dir.join(".slow-start"), "").unwrap();
    wiki.reindex();

    let first = wiki.search("redeploy");
    assert_eq!(first.backend, WikiSearchBackend::SqliteFts);
    assert_eq!(first.status, WikiSearchState::Starting);
    assert_eq!(first.hits[0].path, "wiki/rollback.md");
    wiki.wait_for_qmd("redeploy", "wiki/rollback.md").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn qmd_finds_markdown_notes_of_both_extensions() {
    let tmp = TempDir::new().unwrap();
    let wiki = wiki_with_qmd(&tmp, "space_extensions");
    std::fs::write(
        wiki.dir.join("long.markdown"),
        "# Long\n\nThe fridge has a second shelf.\n",
    )
    .unwrap();
    wiki.reindex();
    wiki.wait_for_qmd("shelf", "wiki/long.markdown").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn full_text_answers_when_qmd_fails() {
    let tmp = TempDir::new().unwrap();
    let wiki = wiki_with_qmd(&tmp, "space_failing");
    wiki.reindex();
    wiki.wait_for_qmd("fridge", "wiki/kitchen.md").await;

    let res = wiki.search("crash fridge");
    assert_eq!(res.backend, WikiSearchBackend::SqliteFts);
    assert_eq!(res.status, WikiSearchState::Failed);
    assert_eq!(res.hits[0].path, "wiki/kitchen.md");

    // qmd is not started again on every search.
    let res = wiki.search("fridge");
    assert_eq!(res.backend, WikiSearchBackend::SqliteFts);
    assert_eq!(res.status, WikiSearchState::Failed);
}
