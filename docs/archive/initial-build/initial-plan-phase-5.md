> Historical build record, not the runbook. For current docs see [docs/README.md](../../README.md).

# 5 · Memory and inline self-improvement

[Plan and decisions](initial-plan.md) · Previous: [Crab](initial-plan-phase-4.md) · Next: [Delegation](initial-plan-phase-6.md)

**Goal:** the agent can learn directly and suggest changing how it works. The owner remains the author of its standing instructions. No review destination or generic approval framework.

## 5.1 One folder, two outcomes

- [ ] Expose a natural working copy of the agent's own directory. Use the phase 4 snapshot as the comparison base. Explicit host operations can return an immediate result; reconcile plain shell/editor writes at tool boundaries where possible and always before teardown. Verify capture on each backend before relying on it.
- [ ] Discriminate by normalized destination: `MEMORY.md` and regular Markdown notes under `memory/` are direct; `SOUL.md`, `agent.yaml` and other supported core content become proposals. Reject symlinks, traversal, oversized or unsupported files with a useful reason. Never interpret memory as authority to change grants.
- [ ] Use revision checks for memory. On simultaneous edits merge only unambiguous changes, otherwise preserve both drafts as recoverable notes and tell the agent. No waiting on a user for routine memory. Test compaction and re-spawn with a short index linking longer notes.
- [ ] Distinguish staged bytes from effective config. No staged edit affects live tools, grants or subsequent launches. Return `saved`, `proposed` with ID, or `not saved` with reason through a harness-visible message. For shell writes never imply the local file write itself failed if only publication is pending.

**Accept:** in one turn an agent adds a linked note and edits its own instructions using a normal file tool. The memory is durable now; Git shows no canonical identity change. The agent reports the correct two outcomes. Repeat with shell writes and cancellation during teardown.

## 5.2 Separate personality from operations

- [ ] Keep Polvo’s required workspace capabilities in the product, not a user-replaceable prompt. Let Polvo suggest changes to personality, name, appearance and its editable habit of asking questions and confirming a plan. Render the exact diff, including removal of the confirmation guidance.
- [ ] Test three paths: one conversational override, a permanent direct user edit, and Polvo proposing the same permanent change. Only the last needs a proposal. Rejection preserves current guidance. Acceptance creates a checkpoint and changes the next launch; no backend approval flag is involved.

**Accept:** a customized Polvo can still manage the workspace. Removing planning guidance never removes identity-edit proposals or the sandbox boundary.

## 5.3 Put the decision in the conversation

- [ ] Persist proposal ID, space, author agent, originating run/thread, base revision, proposed bytes/diff, reason, timestamps and state outside Git. Group related changes from one intent. Deduplicate repeated scans and mark superseded drafts. Validate YAML and show newly requested access explicitly.
- [ ] Render an inline card with concise rationale, expandable diff and **Apply**, **Reject**, **Steer**. Surface an unobtrusive marker on the originating thread so a closed tab is discoverable. Child proposals link back from the parent. Do not block unrelated work.
- [ ] Apply checks current revision and schema again, writes through phase 2 and records the decision. Apply all related files consistently or recover cleanly. A stale diff offers compare/regenerate, never overwrites the owner's edit. Reject leaves files untouched. Steer sends feedback back to the author for a replacement, not an approval.
- [ ] Persist an outcome event for the author, delivered to a running session at a safe boundary or on next interaction. Never start a paid run just because a decision occurred. Explain that approved identity changes take effect on next launch. User edits through Settings and the file pane bypass proposals.

**Exit gate:** test apply twice, reject, steer/revise, stale base, invalid YAML, owner edit during review and restart with a pending card. Verify no hidden setting can self-grant credentials. Confirm there is still no review queue, strip badge destination or prompt for ordinary project work.
