mod support;

use std::os::unix::fs::PermissionsExt;

use polvo::proposals::steer_proposal;
use polvo::runtime::{RoutedRuntime, Runtime, RuntimeEvent, TurnRequest};
use polvo::spaces::git::git_run;
use polvo::types::{AgentFileItem, ProposalState, RunOutcome};
use support::Fixture;

/// An agent without tools. On the first turn it writes memory, its identity, a wiki note, a task and a
/// file that Polvo does not know, and creates a skill with a script. On the second turn it edits that
/// script and puts a Git repository in the wiki, and on a third it only writes memory. It keeps what
/// Polvo sends it in `received`, with the identity file that waits for the owner.
const AGENT: &str = r##"
import glob, os, runpy, subprocess, sys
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
    os.makedirs(sys.argv[3] + "/tasks/report")
    open(sys.argv[3] + "/tasks/report/report.md", "w").write("# Send the report\n")
else:
    open("MEMORY.md", "a").write("Again.\n")
    open(script, "w").write("echo two\n")
    if os.path.exists("../waiting"):
        received.write("waiting: " + open("../waiting/SOUL.md").read())
    subprocess.run(["git", "init", wiki + "/clone"], check=True, stdout=sys.stderr)
    open(wiki + "/clone/note.md", "w").write("# Clone\n")
runpy.run_path(sys.argv[2])
"##;

/// The only test in this file, because it sets an environment variable.
#[test]
fn an_agent_that_only_writes_files_gets_everything_saved_before_its_run_ends() {
    let fx = Fixture::new(0);
    let (space, storage) = (&fx.space_dir, &fx.storage);
    let workcopies_dir = &fx.services.workcopies_dir;
    let script = fx.tmp.path().join("agent.py");
    std::fs::write(&script, AGENT).unwrap();
    let received = fx.tmp.path().join("received");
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

    let runtime = RoutedRuntime::new(fx.live_runtime());

    // Runs a turn. The sink holds one event, so the runtime cannot run ahead of this loop: what is
    // on disk when the end arrives was saved before it.
    let turn = async |request_id: &str| -> Vec<String> {
        let sent = storage.enqueue_send(
            &fx.space_id,
            "me",
            &request_id.into(),
            &fx.thread_id,
            "hello",
            request_id,
        );
        let run_id = sent.unwrap().ack.run_id;
        let (sink, mut events) = tokio::sync::mpsc::channel(1);
        let request = TurnRequest {
            space_id: fx.space_id.clone(),
            agent_id: "polvo".into(),
            thread_id: fx.thread_id.clone(),
            run_id: run_id.clone(),
            text: "hello".to_string(),
            project_dir: space.to_string_lossy().to_string(),
            harness_override: Some("claude".to_string()),
            ..Default::default()
        };
        let at_the_end = async {
            while let Some(event) = events.recv().await {
                if let RuntimeEvent::RunFinished { outcome, error } = event {
                    assert_eq!(outcome, RunOutcome::Succeeded, "{error:?}");
                    storage
                        .record_run_finished(&fx.space_id, &fx.thread_id, &run_id, outcome, error)
                        .unwrap();
                    let syncs = storage
                        .get_thread_snapshot(&fx.space_id, &fx.thread_id)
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
    // What came with the message, without the system prompt.
    let message = || {
        let prompt = prompt();
        let mut lines = prompt.lines();
        lines
            .find(|line| line.contains("session/prompt"))
            .unwrap()
            .to_string()
    };
    let last_commit = |path: &str| git_run(space, &["log", "-1", "--format=%s", "--", path]);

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
        assert!(!message().contains("waits for the owner"));
        assert_eq!(
            last_commit("wiki/fridays.md").unwrap().trim(),
            "[polvo] Update the wiki"
        );
        assert_eq!(
            last_commit("tasks/report/report.md").unwrap().trim(),
            "[polvo] Update tasks and workflows"
        );
        let found = fx
            .services
            .wiki_index
            .search(&fx.space_id, &space.join("wiki"), "zebra", 5);
        assert_eq!(found.unwrap().hits.len(), 1);

        assert_eq!(
            turn("second").await,
            ["saved MEMORY.md", "saved skills/reports"]
        );
        assert!(prompt().contains("- ideas.txt: "));
        assert!(prompt().contains("- drafts/ideas.txt"));
        // The agent can read a change that waits for the owner, to keep it in a new one, and its
        // text is not in the message.
        assert!(prompt().contains("waiting: # Polvo\nWrites reports.\n"));
        assert!(message().contains("Your change to SOUL.md waits for the owner."));
        assert!(!message().contains("Writes reports."));
        assert_eq!(last_commit("wiki/clone").unwrap(), "");

        let waiting = storage.list_proposals(&fx.space_id, Some(ProposalState::Pending), None);
        let [proposal] = &waiting.unwrap()[..] else {
            panic!("one proposal waits");
        };
        steer_proposal(storage, &fx.space_id, &proposal.id, "Say which reports.").unwrap();
        for told in [true, false] {
            turn(if told { "third" } else { "fourth" }).await;
            assert_eq!(message().contains("was steered: Say which reports."), told);
            assert!(!message().contains("waits for the owner"));
            assert!(!prompt().contains("waiting: "));
        }
    });

    let memory = std::fs::read_to_string(space.join("agents/polvo/MEMORY.md")).unwrap();
    assert!(memory.contains("Reports go out on Friday."));
    let script = space.join("skills/reports/scripts/run.sh");
    assert_eq!(std::fs::read_to_string(&script).unwrap(), "echo two\n");
    assert_eq!(
        script.metadata().unwrap().permissions().mode() & 0o777,
        0o755
    );
    assert_eq!(std::fs::read_dir(workcopies_dir).unwrap().count(), 0);
}
