# Implementing Polvo v2

**Ready to start phase 1, not cleared for unattended release.** The runnable product today is a browser simulation. There is no Rust service or checked-in browser regression suite. Build one real chat path before extending the rest of the app. A green frontend build is not a sandbox test.

## Reading order and boundaries

1. Read the [hub](initial-plan.md) for product decisions, scope and phase dependencies. The [brief](../../BRIEF.md) is historical intent. Read the active phase and its acceptance gate, not all eight phases for every task.
2. Run the [prototype](../../README.md). Preserve v2 gestures, layout and visible outcomes unless a confirmed decision supersedes them. A missing screen is not a cancellation of a planned feature: e.g. History, backlinks, proposal cards, run controls and first-use recovery still need implementation. Never infer security, persistence or scheduling policy from the demo.
3. Verify APIs against the exact Sandcrab revision under test. Keep the dependency pin and any overrides separate. Study `../polvo-bot` for specific behavioral questions only; [ACP study](initial-plan-phase-7.md#70-required-study-before-probes-and-implementation) is mandatory before vendor probes. Neither sibling is an edit target. If a reference is missing, report the affected check, not a fabricated result.
4. The contracts below are **working implementation defaults**, not existing APIs. The orchestrator records changes and updates affected tests and phases together. Escalate conflicts in product intent, permissions or data ownership rather than silently choosing a default.

## First dispatch

For a new implementation session, start with [phase 1](initial-plan-phase-1.md). Suggested assignments are for the coding team, unrelated to Polvo’s runtime agent roles. Respect the user’s current write permissions: for read-only exploration, both researchers return evidence and the orchestrator writes all changes.

| Owner | Independent first assignment | Return before integration |
|---|---|---|
| Astra · integration | Verify clean baseline, revisions, rights and host prerequisites. Own root manifests, lockfiles, migrations, HTTP boundary and shared fixtures. Define a test space, thread and disposable project. | One reproducible build, authenticated loopback health and a command/event fixture consumed by both sides. |
| Sol · runtime | Trace the pinned builder, session journal, guest and teardown. After the scaffold lands, isolate the probe in the assigned Rust runtime module. | Scripted restart result **and separately** live guest write, denied write, cancellation and cleanup evidence. |
| Luna · web | Record current desktop/mobile chat and preview behavior. After the fixture lands, connect one pane through a client boundary; leave workspace tree operations intact. | Repeatable browser test for send, stream, disconnect, reconnect, stop and no duplicate message. |

Give each task a base revision, owned paths, inputs, excluded work, test command and stop condition. Require changed paths, results and unverified assumptions back. One writer per file; route shared changes to the integrator. Do not launch independent implementations of the same contract. The orchestrator reviews the combined diff and reruns the gate on the integrated tree.

**First join:** send a prompt in v2, observe one real guest file change in the fixture, disconnect during output, reopen the same thread, then cancel a second turn. Verify the read-only sentinel, usage, terminal events and cleanup independently of the UI. Record separate outcomes for provider, broker, worktree, qmd and vendor probes. An unavailable vendor does not justify replacing Crab or fabricating parity.

## Integration contract

Start with same-origin JSON and a resumable per-space event stream. Freeze small versioned request, response, error and replay examples in the repo before parallel client/server implementation. Do not expose raw Sandcrab or ACP frames to React.

- **Scope:** use a local registration key (`space_id` on the wire) distinct from portable `space.yaml` identity. Two clones cannot inherit each other’s runtime records. Resolve the authenticated installation and membership server-side on every operation. `(space_id, agent_id)` identifies a local agent. An explicit profile link shares only identity fields; it never authorizes another space. Check current main designation at dispatch, not a display name.
- **Resources:** address files by registered root ID and relative path, never arbitrary host paths. Save with expected revision; return the current revision on conflict without discarding the draft. The Git tree owns configuration; local storage owns bindings, journals and runtime records. Secrets go to a protected host store, never to tracked files, stream fixtures or browser persistence.
- **Conversation:** a thread belongs to one local agent; a pane only references it. Opening an empty composer never starts a run. Persist a submitted message and its run together. A retry of failed work gets a new run ID; a network retransmission does not. For delegated work also persist parent run, plan ID, accepted revision, step ID and attempt ID. A provider-internal retry is not a fresh DAG attempt.
- **Commands:** scope `request_id` to the caller and space. Atomically persist the accepted result and queued work before acknowledging. Same ID and same payload returns the original result, even after restart; different payload conflicts. Reject concurrent sends to an active thread with the current run reference. Stop targets a specific run, not whichever pane is active. Errors need a stable code, safe message and actionable retry or repair instructions.
- **Replay:** return a consistent snapshot and its high-water cursor. Persist ordered changes before publishing. Subscribe strictly after that cursor; deduplicate by space and cursor. On a gap or expired cursor, refresh the snapshot, retaining unsent drafts. Scope late responses to the originating space. A native session sequence is not a space cursor. Coalesce streaming text if needed, but preserve the final transcript and one terminal transition per attempt.
- **Failure:** browser close only unsubscribes. Recheck grants on resume; revoke live proxy access immediately. A cancel acknowledgement is not proof of teardown. Reconcile interrupted operations against durable evidence before retrying; when an external side effect is uncertain, mark interrupted and expose recovery rather than silently repeating it.

Example fixture for a pre-existing thread (illustrative fields, not implemented endpoints):

```json
{"v":1,"command":"send","space_id":"s1","thread_id":"t1","request_id":"q1","text":"Create note.md"}
```

```json
{"v":1,"space_id":"s1","request_id":"q1","message_id":"m1","run_id":"r1"}
```

```json
{"v":1,"space_id":"s1","cursor":42,"thread_id":"t1","run_id":"r1","kind":"run.finished","data":{"outcome":"succeeded"}}
```

Test losing the acknowledgement and resending `q1`: same `m1` and `r1`, one file edit. Replaying cursor 42 twice cannot append another answer or charge. Switching to a clone and submitting `t1` must fail without revealing its transcript.

## Remaining joins

| After | Work that can overlap | Required evidence before proceeding |
|---|---|---|
| 1 | [Space writer and bindings](initial-plan-phase-2.md), [wiki indexing](initial-plan-wiki.md) and [web characterization](initial-plan-phase-3.md) | Reopen, clone and edit externally; Settings and Files agree, conflicting drafts survive, no inherited grants. |
| 2–3 | [Crab sessions, broker and usage](initial-plan-phase-4.md) with UI consuming the agreed events | Dogfood a real project. Check denial, cancellation, restart, billing dedupe and no leaked canaries. |
| 4 | [Proposals](initial-plan-phase-5.md), [vendor adapters](initial-plan-phase-7.md) and [Overview queries](initial-plan-phase-8.md) | Exercise a stale proposal and direct memory write. Do not wait for release to record charges. |
| 5 | [DAG scheduler and worktrees](initial-plan-phase-6.md), graph UI and vendor parity | Parallel branches join, recovery preserves evidence, combined tests pass; repeat on both adapters. |
| 6–7 | Release integration | Run phase 8 on a clean machine; verify rights, supported platform matrix and all three destinations. |

Record each gate with revision, host, dependency versions, exact command, expected vs observed result and remaining blockers. Distinguish **fixture**, **live**, **blocked** and **not run**. Keep secrets, personal projects and raw provider transcripts out of evidence. Stop affected work for missing authorization, unsafe isolation, destructive migration risk or unresolved redistribution terms. Do not weaken a gate to finish a phase.
