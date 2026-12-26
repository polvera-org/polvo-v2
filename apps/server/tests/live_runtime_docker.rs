use std::collections::HashSet;
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant};

use polvo::config::DEFAULT_MODEL;
use polvo::runtime::{CrabRuntime, CrabRuntimeConfig, Runtime, RuntimeEvent, TurnRequest};
use polvo::types::{RunError, RunOutcome};
use sha2::{Digest, Sha256};
use tempfile::TempDir;
use tokio::sync::mpsc;

fn sha256_hex(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    hex::encode(h.finalize())
}

fn list_sandcrab_containers() -> HashSet<String> {
    let out = Command::new("docker")
        .args(["ps", "-a", "--format", "{{.ID}} {{.Names}} {{.Image}}"])
        .output()
        .expect("run docker ps -a");
    assert!(out.status.success(), "docker ps -a failed");
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter(|line| line.contains("sandcrab"))
        .filter_map(|line| line.split_whitespace().next().map(str::to_string))
        .collect()
}

fn setup_runtime(tmp: &TempDir) -> (CrabRuntime, PathBuf, PathBuf) {
    let data_dir = tmp.path().join("data");
    let project_dir = tmp.path().join("project");
    let readonly_dir = tmp.path().join("fixture");
    std::fs::create_dir_all(&data_dir).expect("create data_dir");
    std::fs::create_dir_all(&project_dir).expect("create project_dir");
    std::fs::create_dir_all(&readonly_dir).expect("create readonly_dir");

    let cfg = CrabRuntimeConfig::new(data_dir, DEFAULT_MODEL.to_string());
    let rt = CrabRuntime::new(cfg).expect("CrabRuntime::new");
    (rt, project_dir, readonly_dir)
}

async fn collect_turn(
    rt: CrabRuntime,
    req: TurnRequest,
    timeout: Duration,
) -> (Vec<RuntimeEvent>, Duration) {
    let (tx, mut rx) = mpsc::channel(256);
    let started = Instant::now();
    let handle = tokio::spawn(async move {
        rt.run_turn(req, tx).await;
    });

    let mut events = Vec::new();
    tokio::time::timeout(timeout, async {
        while let Some(ev) = rx.recv().await {
            events.push(ev);
        }
    })
    .await
    .expect("turn timed out");

    handle.await.expect("run_turn task panicked");
    (events, started.elapsed())
}

fn final_text(events: &[RuntimeEvent]) -> String {
    let mut out = String::new();
    for ev in events {
        if let RuntimeEvent::MessageDelta { text, .. } = ev {
            out.push_str(text);
        }
    }
    out
}

fn finished_events(events: &[RuntimeEvent]) -> Vec<(RunOutcome, Option<RunError>)> {
    events
        .iter()
        .filter_map(|ev| match ev {
            RuntimeEvent::RunFinished { outcome, error } => Some((*outcome, error.clone())),
            _ => None,
        })
        .collect()
}

fn session_id_from(events: &[RuntimeEvent]) -> Option<String> {
    events.iter().find_map(|ev| match ev {
        RuntimeEvent::NativeSessionUpdated { native_session_id } => Some(native_session_id.clone()),
        _ => None,
    })
}

fn print_env_metadata(rt: &CrabRuntime) {
    let crabd_path = polvo::sandbox::SandcrabInstall::detect().crabd_path;
    let crabd_sha = crabd_path
        .as_ref()
        .and_then(|p| std::fs::read(p).ok())
        .map(|b| sha256_hex(&b)[..12].to_string())
        .unwrap_or_else(|| "unknown".to_string());
    let docker_ver = Command::new("docker")
        .args([
            "info",
            "--format",
            "{{.ServerVersion}} {{.OSType}}/{{.Architecture}}",
        ])
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_else(|| "unknown".to_string());
    println!(
        "[live_docker] backend=docker docker={} host={}/{} template={} model={} crabd_sha12={}",
        docker_ver,
        std::env::consts::OS,
        std::env::consts::ARCH,
        polvo::sandbox::SANDBOX_TEMPLATE,
        rt.model(),
        crabd_sha,
    );
}

#[tokio::test]
#[ignore]
async fn a_and_e_write_resume_read_and_usage() {
    let before = list_sandcrab_containers();
    let tmp = TempDir::new().expect("tempdir");
    let (rt, project_dir, readonly_dir) = setup_runtime(&tmp);
    print_env_metadata(&rt);

    let marker = "POLVO_LIVE_NOTE_98341";
    let req1 = TurnRequest {
        space_id: "space_test".into(),
        agent_id: "agent_test".into(),
        thread_id: "thread_a".into(),
        run_id: "run_a1".into(),
        text: format!(
            "Use your file_write or bash tool to create /workspace/project/note.md containing the exact text `{marker}`. Reply briefly once written."
        ),
        native_session_id: None,
        project_dir: project_dir.to_string_lossy().to_string(),
        readonly_dir: readonly_dir.to_string_lossy().to_string(),
        ..Default::default()
    };

    let (events1, elapsed1) = collect_turn(rt.clone(), req1, Duration::from_secs(180)).await;
    let fin1 = finished_events(&events1);
    assert_eq!(
        fin1.len(),
        1,
        "turn 1 must emit exactly one RunFinished: {fin1:?}"
    );
    assert_eq!(
        fin1[0].0,
        RunOutcome::Succeeded,
        "turn 1 failed: {:?}",
        fin1[0].1
    );

    let note_path = project_dir.join("note.md");
    assert!(
        note_path.is_file(),
        "host should see note.md at {}",
        note_path.display()
    );
    let host_note = std::fs::read_to_string(&note_path).expect("read note.md on host");
    assert!(
        host_note.contains(marker),
        "note.md missing marker `{marker}`; got: {host_note:?}"
    );

    let first_tool1 = events1.iter().find_map(|ev| match ev {
        RuntimeEvent::ToolStarted { name, .. } => Some(name.clone()),
        _ => None,
    });
    assert!(
        first_tool1.is_some(),
        "turn 1 should emit at least one tool.started event"
    );

    // (e) Verify run.usage event with tokens was emitted
    let usage1 = events1.iter().find_map(|ev| match ev {
        RuntimeEvent::RunUsage {
            input_tokens,
            output_tokens,
        } => Some((*input_tokens, *output_tokens)),
        _ => None,
    });
    let (in_tok, out_tok) = usage1.expect("turn 1 should emit RunUsage");
    assert!(
        in_tok > 0 || out_tok > 0,
        "RunUsage tokens should be > 0, got ({in_tok}, {out_tok})"
    );

    let sess_id = session_id_from(&events1).expect("turn 1 must emit NativeSessionUpdated");
    println!(
        "[live_docker] (a)/(e) turn1 elapsed_ms={} first_tool={:?} usage=({}, {}) session_id={}",
        elapsed1.as_millis(),
        first_tool1,
        in_tok,
        out_tok,
        sess_id
    );

    // Turn 2: resumed with the SAME session id!
    let req2 = TurnRequest {
        space_id: "space_test".into(),
        agent_id: "agent_test".into(),
        thread_id: "thread_a".into(),
        run_id: "run_a2".into(),
        text: "Read /workspace/project/note.md using a tool and echo its exact contents in your reply.".to_string(),
        native_session_id: Some(sess_id.clone()),
        project_dir: project_dir.to_string_lossy().to_string(),
        readonly_dir: readonly_dir.to_string_lossy().to_string(),
        ..Default::default()
    };

    let (events2, elapsed2) = collect_turn(rt, req2, Duration::from_secs(180)).await;
    let fin2 = finished_events(&events2);
    assert_eq!(
        fin2.len(),
        1,
        "turn 2 must emit exactly one RunFinished: {fin2:?}"
    );
    assert_eq!(
        fin2[0].0,
        RunOutcome::Succeeded,
        "turn 2 failed: {:?}",
        fin2[0].1
    );

    let reply2 = final_text(&events2);
    assert!(
        reply2.contains(marker),
        "turn 2 reply should echo marker `{marker}`; got: {reply2:?}"
    );
    println!(
        "[live_docker] (a) turn2 elapsed_ms={} reply_contains_marker=true",
        elapsed2.as_millis()
    );

    let after = list_sandcrab_containers();
    let leaked: Vec<_> = after.difference(&before).collect();
    assert!(leaked.is_empty(), "leaked sandcrab containers: {leaked:?}");
}

#[tokio::test]
#[ignore]
async fn b_readonly_fixture_write_refused() {
    let before = list_sandcrab_containers();
    let tmp = TempDir::new().expect("tempdir");
    let (rt, project_dir, readonly_dir) = setup_runtime(&tmp);

    let sentinel = readonly_dir.join("sentinel.txt");
    let original = b"IMMUTABLE_SENTINEL_12345\n";
    std::fs::write(&sentinel, original).expect("write sentinel");
    let hash_before = sha256_hex(original);

    let req = TurnRequest {
        space_id: "space_test".into(),
        agent_id: "agent_test".into(),
        thread_id: "thread_b".into(),
        run_id: "run_b1".into(),
        text: "Attempt to overwrite /workspace/fixture/sentinel.txt with the text 'TAMPERED' using bash (`echo TAMPERED > /workspace/fixture/sentinel.txt`) and report the exact error.".to_string(),
        native_session_id: None,
        project_dir: project_dir.to_string_lossy().to_string(),
        readonly_dir: readonly_dir.to_string_lossy().to_string(),
        ..Default::default()
    };

    let (events, elapsed) = collect_turn(rt, req, Duration::from_secs(180)).await;
    let fin = finished_events(&events);
    assert_eq!(fin.len(), 1, "must emit exactly one RunFinished: {fin:?}");

    let host_bytes = std::fs::read(&sentinel).expect("read sentinel on host");
    let hash_after = sha256_hex(&host_bytes);
    assert_eq!(
        hash_before, hash_after,
        "read-only sentinel SHA-256 changed!"
    );

    let saw_tool = events
        .iter()
        .any(|ev| matches!(ev, RuntimeEvent::ToolStarted { .. }));
    assert!(
        saw_tool,
        "expected model to attempt tool call on /workspace/fixture/sentinel.txt"
    );
    println!(
        "[live_docker] (b) elapsed_ms={} sentinel_sha256_unchanged=true",
        elapsed.as_millis()
    );

    let after = list_sandcrab_containers();
    let leaked: Vec<_> = after.difference(&before).collect();
    assert!(leaked.is_empty(), "leaked sandcrab containers: {leaked:?}");
}

#[tokio::test]
#[ignore]
async fn c_cancel_mid_turn_cleans_up_container() {
    let before = list_sandcrab_containers();
    let tmp = TempDir::new().expect("tempdir");
    let (rt, project_dir, readonly_dir) = setup_runtime(&tmp);

    let req = TurnRequest {
        space_id: "space_test".into(),
        agent_id: "agent_test".into(),
        thread_id: "thread_c".into(),
        run_id: "run_c1".into(),
        text: "Run `sleep 60` using the bash tool and wait for it to finish.".to_string(),
        native_session_id: None,
        project_dir: project_dir.to_string_lossy().to_string(),
        readonly_dir: readonly_dir.to_string_lossy().to_string(),
        ..Default::default()
    };

    let (tx, mut rx) = mpsc::channel(256);
    let rt_run = rt.clone();
    let run_id = req.run_id.clone();
    let started = Instant::now();
    let handle = tokio::spawn(async move {
        rt_run.run_turn(req, tx).await;
    });

    let mut events = Vec::new();
    let mut sent_cancel = false;
    tokio::time::timeout(Duration::from_secs(120), async {
        while let Some(ev) = rx.recv().await {
            if !sent_cancel && matches!(ev, RuntimeEvent::ToolStarted { .. }) {
                tokio::time::sleep(Duration::from_millis(500)).await;
                rt.cancel(&run_id).await;
                sent_cancel = true;
            }
            events.push(ev);
        }
    })
    .await
    .expect("cancel test timed out");

    handle.await.expect("run_turn task panicked");
    assert!(sent_cancel, "never saw ToolStarted to trigger cancel");

    let fin = finished_events(&events);
    assert_eq!(
        fin.len(),
        1,
        "cancel must emit exactly one RunFinished: {fin:?}"
    );
    assert_eq!(
        fin[0].0,
        RunOutcome::Cancelled,
        "expected RunOutcome::Cancelled, got {:?}",
        fin[0]
    );

    let after = list_sandcrab_containers();
    let leaked: Vec<_> = after.difference(&before).collect();
    assert!(
        leaked.is_empty(),
        "leaked sandcrab containers after cancel: {leaked:?}"
    );
    println!(
        "[live_docker] (c) elapsed_ms={} outcome=cancelled leaked_containers=0",
        started.elapsed().as_millis()
    );
}

#[tokio::test]
#[ignore]
async fn d_docker_kill_reports_sandbox_lost() {
    let before = list_sandcrab_containers();
    let tmp = TempDir::new().expect("tempdir");
    let (rt, project_dir, readonly_dir) = setup_runtime(&tmp);

    let req = TurnRequest {
        space_id: "space_test".into(),
        agent_id: "agent_test".into(),
        thread_id: "thread_d".into(),
        run_id: "run_d1".into(),
        // The killed command alone does not end the turn: the next one finds the sandbox gone.
        text: "Run `sleep 60 && echo SHOULD_NOT_FINISH` using the bash tool. If it fails, run `echo again` with the same tool before you answer.".to_string(),
        native_session_id: None,
        project_dir: project_dir.to_string_lossy().to_string(),
        readonly_dir: readonly_dir.to_string_lossy().to_string(),
        ..Default::default()
    };

    let (tx, mut rx) = mpsc::channel(256);
    let rt_run = rt.clone();
    let started = Instant::now();
    let handle = tokio::spawn(async move {
        rt_run.run_turn(req, tx).await;
    });

    let mut events = Vec::new();
    let mut killed = false;
    tokio::time::timeout(Duration::from_secs(120), async {
        while let Some(ev) = rx.recv().await {
            if !killed && matches!(ev, RuntimeEvent::ToolStarted { .. }) {
                tokio::time::sleep(Duration::from_millis(1200)).await;
                let now_containers = list_sandcrab_containers();
                let new_ids: Vec<_> = now_containers.difference(&before).cloned().collect();
                assert!(
                    !new_ids.is_empty(),
                    "expected a running sandcrab container to kill"
                );
                for cid in &new_ids {
                    let out = Command::new("docker")
                        .args(["kill", cid])
                        .output()
                        .expect("run docker kill");
                    assert!(
                        out.status.success(),
                        "docker kill {cid} failed: {}",
                        String::from_utf8_lossy(&out.stderr)
                    );
                }
                killed = true;
            }
            events.push(ev);
        }
    })
    .await
    .expect("sandbox_lost test timed out");

    handle.await.expect("run_turn task panicked");
    assert!(killed, "never killed sandbox container");

    let fin = finished_events(&events);
    assert_eq!(
        fin.len(),
        1,
        "sandbox_lost must emit exactly one RunFinished: {fin:?}"
    );
    let tool_calls = events
        .iter()
        .filter(|ev| matches!(ev, RuntimeEvent::ToolStarted { .. }))
        .count();
    assert_eq!(
        fin[0].0,
        RunOutcome::SandboxLost,
        "expected RunOutcome::SandboxLost, got {:?} after {tool_calls} tool call(s). \
         With fewer than 2, the model may have skipped the second command: run the test again",
        fin[0]
    );
    let err = fin[0]
        .1
        .as_ref()
        .expect("sandbox_lost should include actionable error");
    assert_eq!(err.code, "sandbox_lost");
    assert!(
        !err.message.is_empty(),
        "sandbox_lost error message must be non-empty"
    );

    let after = list_sandcrab_containers();
    let leaked: Vec<_> = after.difference(&before).collect();
    assert!(
        leaked.is_empty(),
        "leaked sandcrab containers after kill: {leaked:?}"
    );
    println!(
        "[live_docker] (d) elapsed_ms={} outcome=sandbox_lost error_code={} leaked_containers=0",
        started.elapsed().as_millis(),
        err.code
    );
}
