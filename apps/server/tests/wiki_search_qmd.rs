//! Wiki search with qmd, against a fake docker that runs a fake qmd.

mod support;

use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::Duration;

use http::StatusCode;
use polvo::types::{SpaceId, WikiSearchBackend, WikiSearchResponse, WikiSearchState};
use polvo::wiki::WikiIndexManager;
use polvo::wiki::qmd::QMD_IMAGE;
use serde_json::Value;
use support::{Server, wait_until};
use tempfile::TempDir;

fn fake_docker() {
    static BIN: OnceLock<TempDir> = OnceLock::new();
    BIN.get_or_init(|| {
        let bin = tempfile::tempdir().unwrap();
        let fixture = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/fake_qmd_docker.py"
        );
        std::os::unix::fs::symlink(fixture, bin.path().join("docker")).unwrap();
        let path = format!(
            "{}:{}",
            bin.path().display(),
            std::env::var("PATH").unwrap()
        );
        // SAFETY: set once, before this process starts any docker.
        unsafe {
            std::env::set_var("PATH", path);
            std::env::set_var("HOME", bin.path());
        }
        bin
    });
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

fn wiki_with_qmd(tmp: &TempDir, space: &str) -> Wiki {
    fake_docker();
    let index_root = tmp.path().join("wiki-index");
    let wiki = tmp.path().join("wiki");
    std::fs::create_dir_all(&wiki).unwrap();
    std::fs::create_dir_all(&index_root).unwrap();
    std::fs::write(index_root.join("qmd-image"), QMD_IMAGE).unwrap();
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
        mgr: WikiIndexManager::new(index_root),
        dir: wiki,
        space: space.into(),
    }
}

#[tokio::test]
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
        mgr: WikiIndexManager::new(tmp.path().join("wiki-index")),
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

#[tokio::test]
async fn install_shows_its_steps_then_qmd_is_ready() {
    fake_docker();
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
    // The steps never go back, although the build repeats the lines of earlier steps.
    steps.retain(|s| s.starts_with("Step"));
    assert_eq!(
        steps,
        [
            "Step 1 of 3: downloading Node.js",
            "Step 2 of 3: downloading the search model",
            "Step 3 of 3: installing qmd",
        ]
    );
    let marker = server.services.data_dir.join("wiki-index/qmd-image");
    assert_eq!(std::fs::read_to_string(marker).unwrap(), QMD_IMAGE);
}

#[tokio::test]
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

#[tokio::test]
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

#[tokio::test]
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

#[tokio::test]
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
