//! Measures wiki search on `tests/fixtures/wiki_search`: how often the right note comes first
//! or in the top 3, with full-text search and with qmd, and how long a warm qmd search takes.
//! Needs a sandbox and the network, to install qmd:
//! `cargo test -p polvo --test wiki_search_measure -- --ignored --nocapture`

use std::path::Path;
use std::time::{Duration, Instant};

use polvo::types::{SpaceId, WikiSearchBackend, WikiSearchState};
use polvo::wiki::WikiIndexManager;
use serde::Deserialize;

#[derive(Deserialize)]
struct Question {
    question: String,
    note: String,
}

const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/wiki_search");

/// Prints the hits and returns the median and the slowest search.
fn score(
    mgr: &WikiIndexManager,
    space: &SpaceId,
    wiki: &Path,
    questions: &[Question],
) -> (Duration, Duration) {
    let (mut top1, mut top3, mut by_qmd, mut times) = (0, 0, 0, Vec::new());
    for q in questions {
        let start = Instant::now();
        let res = mgr.search(space, wiki, &q.question, 5).unwrap();
        times.push(start.elapsed());
        let rank = res.hits.iter().position(|hit| hit.path == q.note);
        top1 += usize::from(rank == Some(0));
        top3 += usize::from(rank.is_some_and(|r| r < 3));
        if rank != Some(0) {
            let first = res.hits.first().map(|hit| hit.path.as_str());
            println!("  miss: {:?} -> {first:?}, want {}", q.question, q.note);
        }
        by_qmd += usize::from(res.backend == WikiSearchBackend::Qmd);
    }
    times.sort();
    let (median, max) = (times[times.len() / 2], times[times.len() - 1]);
    println!(
        "  top1 {top1}/{n}, top3 {top3}/{n}, by qmd {by_qmd}/{n}, median {median:?}, max {max:?}",
        n = questions.len()
    );
    (median, max)
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs a sandbox and the network"]
async fn measure_full_text_and_qmd() {
    let questions: Vec<Question> = serde_json::from_str(
        &std::fs::read_to_string(format!("{FIXTURE}/questions.json")).unwrap(),
    )
    .unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let wiki = tmp.path().join("wiki");
    std::fs::create_dir_all(&wiki).unwrap();
    for entry in std::fs::read_dir(Path::new(FIXTURE).join("wiki")).unwrap() {
        let path = entry.unwrap().path();
        std::fs::copy(&path, wiki.join(path.file_name().unwrap())).unwrap();
    }
    let space: SpaceId = "measure".into();

    let fts = WikiIndexManager::new(tmp.path().join("fts"));
    fts.reindex_space(&space, &wiki).unwrap();
    println!("full-text:");
    score(&fts, &space, &wiki, &questions);

    let data_dir = tmp.path().canonicalize().unwrap().join("data");
    let qmd = WikiIndexManager::new(data_dir);
    let start = Instant::now();
    qmd.qmd().install();
    while qmd.qmd().setup().state == WikiSearchState::Installing {
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    let setup = qmd.qmd().setup();
    println!("qmd install: {setup:?} in {:?}", start.elapsed());
    assert_eq!(setup.state, WikiSearchState::Ready);
    qmd.reindex_space(&space, &wiki).unwrap();
    let start = Instant::now();
    while qmd.search(&space, &wiki, "warm up", 5).unwrap().backend != WikiSearchBackend::Qmd {
        assert!(
            start.elapsed() < Duration::from_secs(300),
            "qmd did not start"
        );
        std::thread::sleep(Duration::from_millis(200));
    }
    println!("qmd started and answered in {:?}", start.elapsed());
    // The first start embeds the notes in the background; wait until the vectors are there.
    std::thread::sleep(Duration::from_secs(15));
    println!("qmd:");
    let (median, max) = score(&qmd, &space, &wiki, &questions);
    // The target in docs/archive/plans/semantic-wiki-search.md.
    assert!(median < Duration::from_millis(100), "median {median:?}");
    assert!(max < Duration::from_secs(2), "max {max:?}");

    // An agent's turn ends with a new note: how long until qmd finds it.
    let note = "# Parking\n\nVisitors leave their car in the garage under the building.\n";
    std::fs::write(wiki.join("parking.md"), note).unwrap();
    let start = Instant::now();
    qmd.reindex_space(&space, &wiki).unwrap();
    let found = |res: polvo::types::WikiSearchResponse| {
        res.backend == WikiSearchBackend::Qmd
            && res
                .hits
                .first()
                .is_some_and(|h| h.path == "wiki/parking.md")
    };
    while !found(
        qmd.search(&space, &wiki, "where can a guest put their vehicle", 5)
            .unwrap(),
    ) {
        assert!(
            start.elapsed() < Duration::from_secs(60),
            "the new note was not found"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    println!(
        "a new note was found by meaning {:?} after the reindex",
        start.elapsed()
    );
}
