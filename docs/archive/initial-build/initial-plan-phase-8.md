> Historical build record, not the runbook. For current docs see [docs/README.md](../../README.md).

# 8 · Overview and initial release

[Plan and decisions](initial-plan.md) · Previous: [Vendor harnesses](initial-plan-phase-7.md)

**Goal:** answer three questions at a glance: Who is working? What have we used? What has it cost? Start collecting evidence in phase 4, not here.

## 8.1 Reconcile the numbers in Rust

- [ ] Query one scoped snapshot from local records. Selected space only; no global query or switch. Include as-of time, month boundaries, timezone, source coverage and cursor. Use UTC storage and half-open local calendar month intervals. Keep all-time tokens distinct from month-to-date spend.
- [ ] Count disjoint input, output, cache read and cache write categories. Normalize providers that already include cache in input or reasoning in output. Do not confuse context window occupancy with usage. Count child requests once, never add the parent's rolled-up total again. Include billed attempts even after cancellation.
- [ ] Monthly spend = reported API charges + applicable monthly subscription fees. Use integer money units, group by currency and show both components. Never substitute list prices or estimated API equivalents. Missing billing data marks the total partial, not zero.
- [ ] Record fee, currency, account, space and effective month in Settings. Count a fee once per billing month, not per agent, connection or request. Preserve past fees across plan changes. Until shared-account allocation is decided, follow the prototype: attribute the whole fee once to its billing space, not every space using that account. Test a second space using the same subscription. Never infer allocations from token counts.
- [ ] Count distinct active agents by space and stable agent ID, with separate run counts and queued/waiting labels. Starting/running count as active; a lead only waiting for children is waiting. Open tabs, lingering sandboxes and logged-in accounts do not count.

**Accept:** fixture with two simultaneous runs of one agent, a waiting lead, duplicate usage delivery, one retry, one subscription and one unknown model. Verify exact totals, partial coverage, activity and month rollover including timezone boundaries. Compare a live session to its provider evidence. Example: $20 subscription used by three agents + $4.25 API charges = $24.25, unchanged by quota samples or replay. Switching spaces reveals only that space’s records.

## 8.2 A small, useful Overview

- [x] First row: total tokens so far with category breakdown, this month's spend with API and subscription breakdown, active agents with run count. Show scope and dates in plain language. Zero activity is a normal empty state.
- [ ] Below: compact active roster with familiar characters, current task, elapsed time, harness and link to the actual Workspace pane. Show waiting separately. Opening an active thread restores the current space’s workspace layout.
- [x] Subscription section: use real connected account labels where available and deterministic example utilization/reset windows marked **Preview · sample quota** on each card. No connected accounts means a connect action, not invented subscriptions. No provider polling, scraping, billing API, limit enforcement or routing based on these values.
- [ ] Isolate quota display behind a small data shape: account, window, used/limit or percentage, reset, source and freshness. Later real data can replace the samples without touching accounting. Display stale/disconnected state for real activity; refresh snapshot after reconnect.

**Accept:** only quota contains sample values. A user can distinguish reported charges, configured fees, unavailable data and preview information without a tooltip or color alone. Activity changes after start/stop and reconciles after refresh. Network inspection shows no quota requests.

## 8.3 Release rehearsal

- [ ] Run Rust formatting, lint and tests, frontend typecheck, unit/component tests and production build from clean lockfiles. Run browser flows against the built Rust service, with desktop, narrow screen, keyboard and reduced-motion checks. Verify no legacy services or routes are needed.
- [ ] On each supported target test install, backend prerequisites, first account, restart, reconnect and uninstall without deleting spaces or attached projects. Record supported versions and actual first-run time. Test database migration with a backup and restore rehearsal.
- [ ] Run the hub journey on a clean machine: create space → attach project → direct chat → parallel plan → inspect child and file → restart → resolve proposal → reconcile Overview. Repeat key failure paths: bad YAML, missing project, expired credential, offline provider, sandbox unavailable and interrupted run.
- [ ] Repeat with an ordinary folder and no Git account. Verify automatic history, [wiki discovery after clone](initial-plan-wiki.md), custom Polvo identity, dynamic re-planning and isolated concurrent writers. Check PAT-backed integration separately on disposable remotes.
- [x] Retire the standalone frontend prototype/mock fallback and remove the `live` / `Live` prefix from production components and modules (`LiveChatPane`, `LiveWorkspacePanels`, `LiveCredentialsPanel`, `LiveSpaceGitPanel`, `useLiveThread`, `live.css`, and backend `runtime/live` where appropriate), promoting them directly to the main components and modules.
- [x] Inspect Git status and logs for accidental secret/runtime files. Document what travels with a clone, local backup paths, what survives cancellation, how to revoke credentials and recover unsaved work. Record known limitations and unsupported combinations explicitly.

**Ship when:** every phase exit has evidence, unresolved product decisions are closed or explicitly deferred, ordinary tasks need no approvals, the three destinations are the only destinations, and the only mocked release data is marked subscription quota. Next separate plan: live quota connections. Automations and review queue remain outside this plan.
