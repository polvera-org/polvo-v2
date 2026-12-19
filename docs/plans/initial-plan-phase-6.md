# 6 · Polvo builds the team and runs live plans

[Plan](initial-plan.md) · Previous: [Proposals](initial-plan-phase-5.md) · Next: [Vendor harnesses](initial-plan-phase-7.md)

**Goal:** start with Polvo alone. End with a team that can coordinate, revise, verify and integrate work without needing you to manage the graph. No timers, recurring triggers, automation templates or graph editor.

## 6.1 From conversation to team

- [ ] Default guidance: clarify consequential unknowns, propose an outcome and plan in ordinary language, and ask the user to confirm before dispatch. Polvo can answer simple questions directly. A user can say “just do it” or change this preference permanently per [phase 5](initial-plan-phase-5.md). No approval token, backend waiting gate or mandatory confirmation modal.
- [ ] Inspect existing capabilities before creating specialists. Provide a narrow Rust operation to create a new agent using phase 2’s directory writer: stable ID, purpose, personality, character seed, model default, assigned projects, skills and delegation relationships. Do not mount sibling agent directories. Make creation idempotent and reveal the new character immediately.
- [ ] Proposed default: persist useful specialists and reuse them on later plans. Keep creating a new agent distinct from rewriting an existing one. Record the new folder and delegation relationship together; never silently overwrite an agent or treat creation as authority to edit Polvo’s own core settings. Use a built-in Polvo-to-team delegation rule for new members.

**Accept:** begin with one agent. In a scripted scenario Polvo asks a material question, confirms the initial plan, creates the needed team and starts. Repeat with explicit override and observe immediate dispatch. Retry a creation event and verify one folder, one roster entry and one checkpoint.

## 6.2 Spawn only

- [ ] Polvo submits a goal and finite nodes: ID, agent, task, expected evidence, projects, access mode and dependencies. Single delegation is a one-node plan. Return durable handles immediately, never a synchronous agent answer masquerading as a tool result.
- [ ] Represent arbitrary configured delegation edges from the outset. Initially only Polvo dispatches; a worker can request assistance through Polvo. Store root, parent, ancestry and depth. Later enable bounded nesting (candidate: Polvo depth 0, child 1, grandchild 2) with ancestry cycle checks and a shared concurrency budget. Do not advertise nested execution before it ships.
- [ ] Validate IDs, targets, allowed edges, resources, size and acyclicity before scheduling. Give each child an independent thread, snapshot, journal, sandbox, usage and cancellation. Pass the task, dependency summaries and artifacts, not parent credentials, mounts or full history. Use the child’s own assignments.
- [ ] Persist parent thread/run, plan, revision, node and attempt IDs with events. Deliver compact results once to Polvo via durable notifications. Do not hold an open tool request for a child's lifetime or poll with paid prompts.

**Accept:** invalid graphs launch nothing. A child opens beside its parent as a live independent conversation. A worker can be chatted with directly but cannot recursively dispatch in centralized mode. Test the proposed depth policy independently from enabling it.

## 6.3 Durable scheduling and live revisions

- [ ] One Rust scheduling loop with SQLite transactions. Nodes are blocked, ready, running, succeeded, failed, skipped or cancelled. Claim attempts once. Schedule fairly across independent graphs under a provisional cap of three active workers. A waiting lead yields its worker slot and write leases.
- [ ] Let Polvo add tasks, change pending dependencies, replace pending workers, insert recovery branches and retry failed work without another confirmation. Each change includes expected graph revision, reason and stable operation ID. Validate the entire result and commit atomically. Reject stale or cyclic updates without affecting running work.
- [ ] Preserve completed evidence. Supersede a running node only after explicit cancellation and reconciliation of side effects; do not rewrite its past. Invalidate affected downstream results and schedule fresh verification when inputs change. Show a concise “Plan updated” event with the reason.
- [ ] Block failed dependents, continue unrelated work and let Polvo adapt. Keep attempts distinct. Bound repeated failed recovery; explain a genuine blocker instead of looping indefinitely. User stop cancels descendants and prevents late scheduling. On restart reconcile persisted claims; never blindly repeat a side effect.

**Accept:** inject a failed test, then add diagnosis, a replacement worker and a second test on the same plan. Verify successful unrelated siblings are not rerun. Race an edit with a completion, duplicate a notification, restart mid-attempt and cancel during dispatch. No duplicate work or silent loss of evidence.

## 6.4 Hybrid Git without permanent worktrees

- [ ] Default to the live shared checkout: solo tasks and sequential workers see current edits immediately. Coordinate direct writers across graphs and ordinary chats by canonical project. Claim all needed leases together or defer. Never hold a lease while waiting for another. Distinguish live read-only inspection from tasks needing a stable snapshot.
- [ ] When concurrent writers need the same repo, checkpoint an agreed base and use short-lived task branches/worktrees for parallel changes. Record base commit, target branch, owner and outstanding changes. If uncommitted user work prevents a reliable baseline, serialize instead of stashing or discarding it. Prove guest Git metadata works without exposing unrelated host roots.
- [ ] Before integration refresh the target, account for intervening commits and serialize merges. Agents autonomously commit, resolve conflicts where possible, merge and test the combined result. Push or merge to main when the task calls for it and the provider permits it. No Polvo review queue or per-push permission. See [PAT authority](initial-plan-phase-4.md).
- [ ] Record resulting commit IDs, verification and remote status. A rejected push is not a successful publication. Reconcile uncertain remote results before retrying. Clean up only integrated, clean worktrees; preserve failed or dirty branches for recovery. Fresh tasks start from current state, never a stale worker checkout.

**Accept:** prove a sequence of direct tasks creates zero worktrees. Then run two writers against one repo while the target advances. Verify both changes and the intervening commit survive, combined tests run and temporary trees are cleaned. Repeat with conflicting edits, a dirty user checkout and a denied push; preserve all work and explain the result.

## 6.5 Visible in the conversation

- [ ] Reuse the children strip and a compact plan card: goal, progress, agent characters, current task, dependencies and outcomes. Expand for revision history, evidence, stop/retry and child links. Open a child in a split and jump back. No new destination.
- [ ] Resume Polvo with results, verify the actual outcome against the user’s request, update the shared wiki where useful and report what changed, what was published and what remains unresolved. A failed dependency or missing verification cannot be presented as success.

**Exit demo:** investigate → (fix ∥ document) → verify → integrate. Force a failure and watch Polvo revise the DAG and recover without asking again. Inspect a child proposal, Git history and usage. Repeat with the browser closed and another graph running.
