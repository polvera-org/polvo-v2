use async_trait::async_trait;
use tempfile::TempDir;

use super::*;
use crate::types::RunState;

/// Reports two endings, then never returns.
struct NeverReturns;

#[async_trait]
impl Runtime for NeverReturns {
    async fn run_turn(&self, _req: TurnRequest, sink: mpsc::Sender<RuntimeEvent>) {
        for outcome in [RunOutcome::Succeeded, RunOutcome::Failed] {
            let _ = sink
                .send(RuntimeEvent::RunFinished {
                    outcome,
                    error: None,
                })
                .await;
        }
        std::future::pending::<()>().await;
    }

    async fn cancel(&self, _run_id: &RunId) {}
}

#[tokio::test]
async fn run_ends_with_its_first_outcome_when_the_runtime_never_returns() {
    let tmp = TempDir::new().unwrap();
    let storage = Storage::open(&tmp.path().join("polvo.sqlite3")).unwrap();
    let dir = tmp.path().to_string_lossy().to_string();
    let (space, thread_id) = storage.upsert_dev_space("dev", &dir, &dir).unwrap();
    let sent = storage
        .enqueue_send(
            &space.id,
            "owner",
            &"q1".into(),
            &thread_id,
            "hello",
            "hash",
        )
        .unwrap();

    let hooks = TurnHooks {
        after_turn: |_, _| Box::pin(async {}),
        delegate: |_, _| anyhow::bail!("this test has no teammates"),
        start_workflow: |_, _| anyhow::bail!("this test has no workflows"),
        tasks_done: |_, _, _| {},
    };
    tokio::spawn(run_turn(
        Turns::new(storage.clone(), Arc::new(NeverReturns), hooks, dir.into()),
        TurnRequest {
            space_id: space.id.clone(),
            thread_id: thread_id.clone(),
            run_id: sent.ack.run_id,
            ..Default::default()
        },
        sent.events,
        Duration::from_millis(20),
    ));

    let status = || {
        let snapshot = storage.get_thread_snapshot(&space.id, &thread_id).unwrap();
        snapshot.runs[0].status
    };
    for _ in 0..200 {
        if status() != RunState::Queued {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(status(), RunState::Succeeded);
}
