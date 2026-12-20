use std::path::{Path, PathBuf};
use std::sync::{Arc, Barrier};

use polvo::proposals::{TurnEnd, WorkingCopy, save_working_copy, stage_working_copy};
use polvo::spaces::schema::bootstrap_space;
use polvo::storage::Storage;
use polvo::types::AgentFileItem;
use tempfile::TempDir;

struct Fixture {
    tmp: TempDir,
    space_dir: PathBuf,
    storage: Storage,
    space_id: String,
    thread_id: String,
}

fn fixture() -> Fixture {
    let tmp = TempDir::new().unwrap();
    let space_dir = tmp.path().join("space");
    bootstrap_space(&space_dir, "Memory Space").unwrap();
    let storage = Storage::open(&tmp.path().join("db.sqlite3")).unwrap();
    let (space, _) = storage
        .register_or_open_space(
            &space_dir.to_string_lossy(),
            "memory-space",
            "Memory Space",
            "polvo",
            "test-model",
        )
        .unwrap();
    let thread_id = storage
        .create_thread(&space.id, "polvo", "Chat")
        .unwrap()
        .id;
    Fixture {
        tmp,
        space_dir,
        storage,
        space_id: space.id,
        thread_id,
    }
}

fn append(path: &Path, text: &str) {
    let mut current = std::fs::read_to_string(path).unwrap();
    current.push_str(text);
    std::fs::write(path, current).unwrap();
}

fn start_turn(fx: &Fixture, name: &str, line: &str) -> WorkingCopy {
    let copy = stage_working_copy(
        &fx.tmp.path().join("workcopies"),
        &fx.space_dir,
        &fx.space_id,
        "polvo",
        &fx.thread_id,
        name,
    )
    .unwrap();
    append(&copy.self_dir().join("MEMORY.md"), line);
    copy
}

fn end_turn(storage: &Storage, space_dir: &Path, copy: &WorkingCopy) -> Vec<AgentFileItem> {
    save_working_copy(storage, space_dir, copy, TurnEnd::Succeeded)
        .iter()
        .filter(|event| event.kind == "agent_files.synced")
        .flat_map(|event| {
            serde_json::from_value::<Vec<AgentFileItem>>(event.data["items"].clone()).unwrap()
        })
        .collect()
}

fn memory_file(fx: &Fixture) -> String {
    std::fs::read_to_string(fx.space_dir.join("agents/polvo/MEMORY.md")).unwrap()
}

#[test]
fn memory_lines_from_turns_that_end_one_after_the_other_are_both_kept() {
    let fx = fixture();
    let chat_a = start_turn(&fx, "chat-a", "fact from chat A\n");
    let chat_b = start_turn(&fx, "chat-b", "fact from chat B\n");

    let items_a = end_turn(&fx.storage, &fx.space_dir, &chat_a);
    let items_b = end_turn(&fx.storage, &fx.space_dir, &chat_b);

    assert!(items_a.iter().all(|i| i.action == "saved"), "{items_a:?}");
    assert!(items_b.iter().all(|i| i.action == "saved"), "{items_b:?}");
    let memory = memory_file(&fx);
    assert!(memory.contains("fact from chat A"), "{memory}");
    assert!(memory.contains("fact from chat B"), "{memory}");
}

#[test]
fn memory_lines_from_turns_that_end_together_are_all_kept() {
    for round in 0..10 {
        let fx = fixture();
        let turns = 4;
        let start = Arc::new(Barrier::new(turns));
        let handles: Vec<_> = (0..turns)
            .map(|i| {
                let copy = start_turn(&fx, &format!("chat-{i}"), &format!("fact {i}\n"));
                let storage = fx.storage.clone();
                let space_dir = fx.space_dir.clone();
                let start = start.clone();
                std::thread::spawn(move || {
                    start.wait();
                    end_turn(&storage, &space_dir, &copy)
                })
            })
            .collect();
        for handle in handles {
            handle.join().unwrap();
        }
        let memory = memory_file(&fx);
        for i in 0..turns {
            assert!(
                memory.contains(&format!("fact {i}")),
                "round {round}: lost fact {i}\n{memory}"
            );
        }
    }
}

#[test]
fn an_edit_that_started_from_an_uncommitted_file_is_kept_as_a_draft_not_written_over_the_file() {
    let fx = fixture();
    let memory_path = fx.space_dir.join("agents/polvo/MEMORY.md");
    // The owner has an uncommitted edit when the chat copies the file, then rewrites it again.
    // The text the chat started from is in no commit.
    std::fs::write(&memory_path, "# Memory\nOwner draft.\n").unwrap();
    let chat = start_turn(&fx, "chat", "fact from the chat\n");
    std::fs::write(&memory_path, "# Memory\nOwner rewrote this.\n").unwrap();

    let items = end_turn(&fx.storage, &fx.space_dir, &chat);

    assert_eq!(memory_file(&fx), "# Memory\nOwner rewrote this.\n");
    assert_eq!(items.len(), 1, "{items:?}");
    assert_eq!(items[0].action, "not_saved");
    let draft = "agents/polvo/drafts/MEMORY.md";
    assert_eq!(items[0].draft.as_deref(), Some(draft));
    assert_eq!(
        std::fs::read_to_string(fx.space_dir.join(draft)).unwrap(),
        "# Memory\nOwner draft.\nfact from the chat\n"
    );
}
