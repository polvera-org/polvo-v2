use std::os::unix::fs::PermissionsExt;

use polvo::events::EventHub;
use polvo::runtime::crab::CrabRuntimeServices;
use polvo::runtime::{
    CrabRuntime, CrabRuntimeConfig, RoutedRuntime, Runtime, RuntimeEvent, TurnRequest,
};
use polvo::spaces::git::git_run;
use polvo::spaces::schema::bootstrap_space;
use polvo::storage::Storage;
use polvo::types::{AgentFileItem, RunOutcome};
use polvo::wiki::WikiIndexManager;
use sandcrab_sdk::NetworkPolicy;
use tempfile::TempDir;

/// An agent without tools. On the first turn it writes memory, its identity, a wiki note and a file
/// that Polvo does not know, and creates a skill with a script. On the second turn it edits that
/// script and puts a Git repository in the wiki. It keeps what Polvo sends it in `received`.
const AGENT: &str = r##"
import glob, os, runpy, sys
[mine] = glob.glob(sys.argv[1] + "/*/self")
wiki = sys.argv[3] + "/wiki"
received = open(sys.argv[4], "w", buffering=1)
sys.stdin = (received.write(line) and line for line in sys.stdin)
os.chdir(mine)
script = "skills/reports/scripts/run.sh"
if not os.path.exists(script):
    open("MEMORY.md", "a").write("Reports go out on Friday.\n")
    open("SOUL.md", "w").write("# Polvo\nWrites reports.\n")
    os.makedirs("skills/reports/scripts")
    open("skills/reports/SKILL.md", "w").write("Run scripts/run.sh\n")
    open(script, "w").write("echo one\n")
    os.chmod(script, 0o755)
    open("ideas.txt", "w").write("Charts\n")
    open(wiki + "/fridays.md", "w").write("# Fridays\nThe zebra report.\n")
else:
    open(script, "w").write("echo two\n")
    os.makedirs(wiki + "/clone/.git")
    open(wiki + "/clone/note.md", "w").write("# Clone\n")
runpy.run_path(sys.argv[2])
"##;

/// The only test in this file, because it sets an environment variable.
#[test]
fn an_agent_that_only_writes_files_gets_everything_saved_before_its_run_ends() {
    let tmp = TempDir::new().unwrap();
    let (space, data_dir) = (tmp.path().join("space"), tmp.path().join("data"));
    let workcopies_dir = data_dir.join("workcopies");
    std::fs::create_dir_all(&workcopies_dir).unwrap();
    let script = tmp.path().join("agent.py");
    std::fs::write(&script, AGENT).unwrap();
    let received = tmp.path().join("received");
    let command = format!(
        "python3 {} {} {}/tests/fixtures/fake_acp.py {} {}",
        script.display(),
        workcopies_dir.display(),
        env!("CARGO_MANIFEST_DIR"),
        space.display(),
        received.display(),
    );
    // SAFETY: no other thread of this process runs a test or reads the environment yet.
    unsafe { std::env::set_var("POLVO_ACP_COMMAND", command) };

    bootstrap_space(&space, "Acceptance").unwrap();
    let storage = Storage::open(&data_dir.join("polvo.sqlite3")).unwrap();
    let (rec, _) = storage
        .register_or_open_space(&space.to_string_lossy(), "a", "Acceptance", "polvo", "m")
        .unwrap();
    let thread = storage.create_thread(&rec.id, "polvo", "Chat").unwrap().id;
    let wiki_index = WikiIndexManager::new(data_dir.join("wiki-index"));
    let runtime = RoutedRuntime::new(
        CrabRuntime::new(CrabRuntimeConfig {
            data_dir: data_dir.clone(),
            model: "subq/test".to_string(),
            template: "base".to_string(),
            crabd_path: None,
            templates_dir: None,
            template_pins_dir: None,
            api_key: String::new(),
            allowed_mounts: Vec::new(),
            allow_unpinned_images: false,
            network_policy: NetworkPolicy::Disabled,
        })
        .unwrap()
        .with_services(CrabRuntimeServices {
            storage: storage.clone(),
            secrets: polvo::broker::SecretStore::open_or_create(&data_dir).unwrap(),
            broker: None,
            wiki_index: wiki_index.clone(),
            hub: EventHub::new(),
            workcopies_dir: workcopies_dir.clone(),
            data_dir,
            tools_bridge: None,
        }),
    );

    // Runs a turn. The sink holds one event, so the runtime cannot run ahead of this loop: what is
    // on disk when the end arrives was saved before it.
    let turn = async |request_id: &str| -> Vec<String> {
        let sent = storage.enqueue_send(&rec.id, "me", request_id, &thread, "hello", request_id);
        let run_id = sent.unwrap().ack.run_id;
        let (sink, mut events) = tokio::sync::mpsc::channel(1);
        let request = TurnRequest {
            space_id: rec.id.clone(),
            agent_id: "polvo".to_string(),
            thread_id: thread.clone(),
            run_id: run_id.clone(),
            text: "hello".to_string(),
            native_session_id: None,
            project_dir: space.to_string_lossy().to_string(),
            readonly_dir: String::new(),
            harness_override: Some("claude".to_string()),
            model_override: None,
            account_override: None,
            plans: None,
        };
        let at_the_end = async {
            while let Some(event) = events.recv().await {
                if let RuntimeEvent::RunFinished { outcome, error } = event {
                    assert_eq!(outcome, RunOutcome::Succeeded, "{error:?}");
                    storage
                        .record_run_finished(&rec.id, &thread, &run_id, outcome, error)
                        .unwrap();
                    let syncs = storage
                        .get_thread_snapshot(&rec.id, &thread)
                        .unwrap()
                        .file_syncs;
                    let sync = syncs
                        .into_iter()
                        .find(|sync| sync.run_id == run_id)
                        .unwrap();
                    let line = |item: &AgentFileItem| format!("{} {}", item.action, item.path);
                    return sync.items.iter().map(line).collect();
                }
            }
            panic!("the run did not end");
        };
        tokio::join!(runtime.run_turn(request, sink), at_the_end).1
    };

    let prompt = || std::fs::read_to_string(&received).unwrap();
    let last_commit = |path: &str| git_run(&space, &["log", "-1", "--format=%s", "--", path]);

    tokio::runtime::Runtime::new().unwrap().block_on(async {
        assert_eq!(
            turn("first").await,
            [
                "saved MEMORY.md",
                "not_saved ideas.txt",
                "added skills/reports",
                "proposed SOUL.md"
            ]
        );
        assert!(prompt().contains("/workspace/self"));
        assert!(prompt().contains("- polvo (you): Polvo"));
        assert!(!prompt().contains("Not saved after"));
        assert!(!prompt().contains("+Writes reports."));
        assert_eq!(
            last_commit("wiki/fridays.md").unwrap().trim(),
            "[polvo] Update the wiki"
        );
        let found = wiki_index.search(&rec.id, &space.join("wiki"), "zebra", 5);
        assert_eq!(found.unwrap().hits.len(), 1);

        assert_eq!(turn("second").await, ["saved skills/reports"]);
        assert!(prompt().contains("- ideas.txt: "));
        assert!(prompt().contains("- drafts/ideas.txt"));
        // The agent can only keep a change that still waits for the owner if it sees it.
        assert!(prompt().contains("+Writes reports."));
        assert_eq!(last_commit("wiki/clone").unwrap(), "");
    });

    let memory = std::fs::read_to_string(space.join("agents/polvo/MEMORY.md")).unwrap();
    assert!(memory.contains("Reports go out on Friday."));
    let script = space.join("skills/reports/scripts/run.sh");
    assert_eq!(std::fs::read_to_string(&script).unwrap(), "echo two\n");
    assert_eq!(
        script.metadata().unwrap().permissions().mode() & 0o777,
        0o755
    );
    assert_eq!(std::fs::read_dir(&workcopies_dir).unwrap().count(), 0);
}
