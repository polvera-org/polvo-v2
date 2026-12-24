//! Open pages hear when a file of the space or of its projects changes.

mod support;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::json;
use support::{EventStream, Fixture};

const LIVE: Duration = Duration::from_secs(2);
const QUIET: Duration = Duration::from_millis(1_200);

/// Attaches a project with one file and a build folder.
async fn add_project(fx: &Fixture) -> PathBuf {
    let dir = fx.tmp.path().join("app");
    std::fs::create_dir_all(dir.join("node_modules/lib")).unwrap();
    std::fs::write(dir.join("one.md"), "one\n").unwrap();
    let uri = format!("/api/v1/spaces/{}/projects", fx.space_id);
    let (status, answer) = fx
        .http("POST", &uri, Some(json!({ "local_path": dir })))
        .await;
    assert!(status.is_success(), "{answer}");
    dir
}

/// Opens the stream and skips the changes that the system still reports from before.
async fn open_quiet_stream(fx: &Fixture) -> EventStream {
    let mut stream = fx.open_stream(&fx.space_id).await;
    while stream.next(QUIET).await.is_ok() {}
    stream
}

async fn expect_change(stream: &mut EventStream, what: &str) {
    let event = stream.next(LIVE).await.unwrap_or_else(|_| panic!("{what}"));
    assert_eq!(event.unwrap().kind, "files.changed", "{what}");
    while stream.next(QUIET).await.is_ok() {}
}

async fn expect_nothing(stream: &mut EventStream, what: &str) {
    assert!(stream.next(QUIET).await.is_err(), "{what}");
}

async fn listed(fx: &Fixture) -> String {
    let uri = format!("/api/v1/spaces/{}/files", fx.space_id);
    fx.http("GET", &uri, None).await.1.to_string()
}

#[tokio::test]
async fn pages_hear_when_files_change() {
    let fx = Fixture::new(0);
    let app = add_project(&fx).await;
    let mut stream = open_quiet_stream(&fx).await;

    std::fs::write(app.join("two.md"), "two\n").unwrap();
    expect_change(&mut stream, "a new file").await;
    assert!(listed(&fx).await.contains("two.md"));

    std::fs::write(app.join("two.md"), "more\n").unwrap();
    expect_change(&mut stream, "new text").await;
    std::fs::rename(app.join("two.md"), app.join("three.md")).unwrap();
    expect_change(&mut stream, "a new name").await;
    std::fs::remove_file(app.join("three.md")).unwrap();
    expect_change(&mut stream, "a deleted file").await;

    std::fs::create_dir_all(app.join("docs/deep")).unwrap();
    expect_change(&mut stream, "a new folder").await;
    std::fs::write(app.join("docs/deep/four.md"), "four\n").unwrap();
    expect_change(&mut stream, "a file in a new folder").await;
    std::fs::write(fx.space_dir.join("wiki/note.md"), "note\n").unwrap();
    expect_change(&mut stream, "a note of the space").await;
}

#[tokio::test]
async fn pages_hear_changes_in_a_project_attached_after_they_opened() {
    let fx = Fixture::new(0);
    let mut stream = open_quiet_stream(&fx).await;
    let app = add_project(&fx).await;
    let mut kinds = Vec::new();
    while let Ok(Some(event)) = stream.next(QUIET).await {
        kinds.push(event.kind);
    }
    assert!(kinds.contains(&"projects.changed".to_string()), "{kinds:?}");

    std::fs::write(app.join("two.md"), "two\n").unwrap();
    expect_change(&mut stream, "a new file in the new project").await;
}

/// The watch of the stream is replaced then. The old one is in the pause after a report, so it
/// still holds that of the note, and the new one starts after the note was written.
#[tokio::test]
async fn a_change_just_before_a_project_is_attached_is_not_missed() {
    let fx = Fixture::new(0);
    let mut stream = open_quiet_stream(&fx).await;
    std::fs::write(fx.space_dir.join("wiki/first.md"), "first\n").unwrap();
    let first = stream.next(LIVE).await.unwrap().unwrap();
    assert_eq!(first.kind, "files.changed");
    std::fs::write(fx.space_dir.join("wiki/note.md"), "note\n").unwrap();
    add_project(&fx).await;

    let mut kinds = Vec::new();
    while let Ok(Some(event)) = stream.next(QUIET).await {
        kinds.push(event.kind);
    }
    let attached = kinds.iter().position(|kind| kind == "projects.changed");
    let after = &kinds[attached.expect("the project was not reported")..];
    assert!(after.contains(&"files.changed".to_string()), "{kinds:?}");
}

#[tokio::test]
async fn pages_hear_nothing_when_files_are_read_or_hidden() {
    let fx = Fixture::new(0);
    let app = add_project(&fx).await;
    let outside = fx.tmp.path().join("outside");
    std::fs::create_dir(&outside).unwrap();
    std::os::unix::fs::symlink(&outside, app.join("link")).unwrap();
    let mut stream = open_quiet_stream(&fx).await;

    std::fs::read(app.join("one.md")).unwrap();
    assert!(listed(&fx).await.contains("one.md"));
    for path in ["", "/file?root=projects&path=app/one.md", "/history"] {
        let uri = format!("/api/v1/spaces/{}{path}", fx.space_id);
        let (status, answer) = fx.http("GET", &uri, None).await;
        assert!(status.is_success(), "{path}: {answer}");
    }
    expect_nothing(&mut stream, "reading").await;

    let write = |path: &Path| std::fs::write(path, "hidden\n").unwrap();
    write(&app.join("node_modules/lib/index.js"));
    write(&app.join(".git/info/exclude"));
    write(&app.join("draft.tmp"));
    write(&outside.join("behind-a-link.md"));
    expect_nothing(&mut stream, "files that Files does not show").await;
}

#[tokio::test]
async fn many_changes_are_few_events_and_the_last_one_counts() {
    let fx = Fixture::new(0);
    let app = add_project(&fx).await;
    let mut stream = open_quiet_stream(&fx).await;

    let last = app.join("last.md");
    let writer = tokio::task::spawn_blocking(move || {
        let start = Instant::now();
        for i in 0.. {
            std::fs::write(app.join(format!("file-{}.md", i % 50)), i.to_string()).unwrap();
            // Ends between two events, where a change is the easiest to drop.
            if start.elapsed() > Duration::from_millis(2_250) {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        std::fs::write(app.join("last.md"), "last\n").unwrap();
    });

    // Reads after each event, as a page does. An event can be here before the writer is back
    // from the write that it reports, so the two sides' times say nothing.
    let mut heard = Vec::new();
    let mut read = String::new();
    while stream.next(QUIET).await.is_ok() {
        heard.push(Instant::now());
        read = std::fs::read_to_string(&last).unwrap_or_default();
    }
    writer.await.unwrap();

    for pair in heard.windows(2) {
        assert!(pair[1] - pair[0] > Duration::from_millis(450), "{heard:?}");
    }
    assert!(heard.len() >= 3, "{heard:?}");
    assert_eq!(read, "last\n", "the last change was not sent");
}
