# Codebase quality improvements

Status: in progress · Tracks: issue #1 · Scope: `apps/server` (Rust), `apps/web` (TS), tests, migrations, docs · Rule: [the simplest approach that works](../../AGENTS.md)

The product works and is covered end to end. The problems below are structural: they make change slower and riskier than it needs to be. Steps A–C come first: they fix bugs and delete code, so later steps do not clean up code that is about to go. Steps 1–11 follow, ordered by leverage (impact ÷ cost). Every step must leave `scripts/check.sh` green and be shippable on its own.

## 0 · Findings in one page

**Shape today.** One Rust crate (`polvo`, ~25.6k lines) with 14 top-level modules, 8k lines of integration tests, a React app organised by domain. Ports exist (`Runtime`, storage traits) and the storage idea is right. The failures are in the *boundaries*:

| # | Finding | Evidence |
|---|---|---|
| F1 | **Delivery-plan history leaks into names.** Migrations, tests, e2e specs, comments, fixture strings and docs are named after the build phase, not behaviour. | `0002_phase2_spaces.sql` … `0010_phase5_notices.sql`; `tests/phase{2..8}_*.rs` (17 files); `e2e/phase{3,5,6}-*.spec.ts`; `// Phase 2:` comments in `storage/` and `types/`; test fns `phase2_gate_…`, `live_phase4_dogfood_…`; fixture titles `"Phase 6 Spawn"`. Note the order is also misleading: `0010_phase5_notices` comes after phase 6. |
| F2 | **Module cycles; no layering.** Everything can import everything. | `spaces → runtime`, `runtime → plans`, `plans → runtime`, `spaces → plans`. `spaces::spawn_runtime_turn` is really the run supervisor but lives in `spaces`, and calls `plans::on_child_run_finished` and `plans::drain_parent_resumes` directly. |
| F3 | **Global mutable singleton** wires plans to the runtime. | `plans/runtime_slot.rs` (`OnceLock<Mutex<Option<…>>>`), read from `runtime/plan_tools.rs`, `tools_bridge.rs`, `crab/session.rs`. Tests must call `install_plan_runtime` and cannot run isolated instances. |
| F4 | **Storage facade is redundant *and* bypassed.** | `storage/mod.rs` = 470 lines of pure delegation to `PolvoStore`; yet `.store()` is called 78 times outside `storage/` to skip it. A port trait leaks an adapter type (`storage::sqlite::profiles::AgentLink` in `traits.rs`). Test hook `set_min_cursor_for_test` sits on the production trait. Several methods return anonymous tuples (`(String,String,String,String)`). |
| F5 | **Domain rules live in the SQL adapter.** | `storage/sqlite/plans_finish.rs` (21 state literals), `plans_revise.rs`, `plans_claim.rs`, `plans_control.rs`: retry limits, fair claiming, cancel cascade, graph revision are implemented inside rusqlite transactions. They can only be tested through the DB. |
| F6 | **Primitive obsession.** | 519 `*_id: &str` parameters (space/thread/run/agent/plan ids are interchangeable); lifecycle states are string literals (`"queued"`, `"running"`, `"held"`, `"pending"`…) repeated across 12+ files; `RuntimeEvent::MessageCreated { role: String }`. |
| F7 | **`types/` is a grab-bag.** | Wire DTOs, domain entities and persistence records share files (`types/plans.rs` has `DispatchPlanRequest` (wire) next to `NewPlanRun` (persistence) and constants (policy)). The frontend (`apps/web/src/api/types.ts`, 499 lines) re-declares the wire types by hand. |
| F8 | **HTTP handlers do cross-cutting and business work.** | `authenticate(...)` called manually in 47 handlers, `load_space_root` in 32; each handler builds its own `ApiErrorEnvelope`. `http/plans.rs` resolves the default dispatcher and filters/sorts/truncates the list inline. `handle_send_command` takes 9 args behind `#[allow(clippy::too_many_arguments)]`. |
| F9 | **Composition root is copy-pasted.** | `AppState { … }` is built by hand in `main.rs` and in ≥9 test files (`Fixture::new` / `Harness::new`). `main.rs` (350 lines) also does domain work: mount allow-list building, startup reconciliation. 12 `env::var` reads are scattered over 6 modules. |
| F10 | **SQLite on the async runtime.** | One `Arc<Mutex<Connection>>`, called synchronously from async handlers and tasks; zero `spawn_blocking`. A slow write stalls a tokio worker (and the SSE stream shares them). |
| F11 | **Dead schema and hand-rolled migration runner.** | Tables `git_checkpoints`, `wiki_notes`, `wiki_links`, `wiki_index_state` (0002) are never read or written. The runner repeated a 9-line block per migration (fixed by step 1a). |
| F12 | **Test pyramid is inverted.** | 8k lines of HTTP-level integration tests; only 5 inline unit-test modules in 25k lines. The pure logic worth unit-testing (plan graph, state machine, proposal classification, path confinement) is only reachable through HTTP + SQLite. |
| F13 | **Web: file-size lint shapes the design.** | `limits.test.ts` enforces 500-line files/100-line functions; result is splits by size not responsibility: `SpaceAppWorkspaceShell{,.types,Props}`, `AgentEditor{AccessSection,GrantsAndDialogs,SaveFooter,Body}`, `reducer-thread-{events,messages,runs,tools,upsert}`. `*.types.ts` siblings for single components. |
| F14 | **Stale docs read as current.** | `implementation-handoff.md` says "ready to start phase 1… there is no Rust service". `docs/plans/initial-plan-phase-*.md` and `docs/evidence/phase-*` are build history sitting beside live docs. No architecture doc states the dependency rule. |
| F15 | **Polvo isolated work behind the user's back.** Fixed by step B. | `git/{lease,wire,integrate,recover}.rs` cloned the space repo for overlapping chats, deferred turns when the repo was dirty, merged back, ran the space's `verify.sh` on the host and pushed. |
| F16 | **Tools duplicate the filesystem.** Fixed by step C. | 12 Polvo tools; 6 of them write or read files the agent can already reach. `proposals/workcopy.rs` already saves memory edits and turns identity edits into proposals after a turn. Tool schemas (`crab/context.rs`) and handlers (`runtime/tools.rs`) live apart, which is how `create_skill` ended up advertising `content` and requiring `body`. |

**What is already good (keep):** `Runtime` and storage as traits; contract examples in `contracts/v1/` deserialised by both sides' tests; path confinement in `spaces/fs.rs`; secrets never in Git; durable once-only semantics (operation ids, request ids) with real tests.

## 1 · Target shape

One crate, the same modules, and dependencies that go one way:

```
main → http → plans → turns → { runtime, proposals } → { spaces, wiki } → storage → types
```

- `turns` runs one agent turn: start the runtime, save its events, save its files, report the end. Today that code sits in `spaces`.
- When one module must call back into a higher one, pass it in from `main`. No process globals.
- A check in `scripts/check.sh` fails on a dependency that goes the wrong way.

Left out on purpose, because nothing needs them today: splitting the crate, one storage trait per context, clock and id ports, separate domain, wire and database types, and a database writer thread.

## 2 · Plan, highest leverage first

Each step lists *what*, *why it ranks here*, *acceptance*. Sizes: S ≤ 1 day, M ≤ 3 days, L ≤ 1 week.

### Step A · Small bugs — S — done

- [x] **Duplicate agent rows.** `create_thread` inserts `<space_id>:<agent_id>` when the agent row is missing; `sync_space_agents` then looks only for the plain id and inserts a second row. Resolve both forms in one helper, and merge existing duplicates in a new migration, moving their threads.
- [x] **Handoff keeps the wrong end.** `runtime/handoff.rs` adds messages oldest first and stops at the limit, so recent messages are lost. Keep the newest that fit, in order. Cut on a character boundary; today it can panic on accented text.
- [x] **Empty chat always scrolls.** `.pv-content-empty` is 100% tall and sits below `.pv-context`. Fill the remaining space instead.

**Accept:** a regression test for each; a new space lists one `polvo`; an existing database with duplicates opens with one row and all its threads.

### Step B · Remove the hidden clone system (F15) — M — done

Agents work in the live folders. If parallel work needs a git worktree, the agent creates it. The rest of that design is issue #4.

- [x] Delete writer leases, clones, deferred turns, automatic merge, host `verify.sh` and automatic push, with their storage methods, types and tests.
- [x] Turns start right away, whether or not the space has uncommitted files. Keep turns within one conversation in order.
- [x] Polvo's own commits to the space repo (checkpoints) must be safe when several turns finish together.
- [x] Upgrades: an existing database opens, a turn deferred by the old version does not hang forever, and `.polvo-git-checkouts` is never deleted. Log the path of leftover copies.

**Accept:** two chats in one space overlap with a clean and with a dirty repo; nothing in `apps/server/src` clones, merges, pushes or runs `verify.sh` for a turn.

### Step C · Files first, fewer agent tools (F16) — M — done

Rule: if it changes what something *is*, it is a file. If it makes something *happen now*, it is a tool.

**Tools.** Keep `create_agent`, `submit_plan`, `delegate_task`, `revise_plan`, `wiki_search`. Delete the other seven. `list_agents` becomes a short team list in the main agent's prompt. Define each tool once, schema and handler together, with a test that calls every tool using its own schema.

**One save, after the turn.** Before a turn, Polvo copies the agent's folder and its assigned skills to `self/`, with an untouched copy beside it in `base/`. Once the sandbox has stopped, and before the run is reported as finished, one function compares the two and saves the changes. Crab, ACP and crash recovery all call it. The save in the middle of a turn goes away. One lock per space covers every Polvo write to `agents/` and `skills/`.

| What the agent did | Nobody else changed it | Someone else changed it |
|---|---|---|
| Edited memory | Save | Merge if clear, otherwise draft |
| Deleted a memory file | Delete | Keep the file |
| Added `skills/<name>/` with a `SKILL.md` | Add to the catalog and assign | Name taken: draft |
| Edited an assigned skill | Save the folder to the catalog | Draft of the folder |
| Deleted a skill folder | Unassign; the catalog keeps it | Same |
| Edited `SOUL.md` or `agent.yaml` | Proposal | Draft |

- A draft is the agent's version in `agents/<id>/drafts/`. The user sees it in Files and the agent gets it back in `self/drafts/`.
- If the turn failed, was cancelled or crashed: save memory edits, make proposals, turn skill changes into drafts, ignore deletions.
- Polvo adds and removes the agent's own skills in `agent.yaml` directly. Other edits to that file are a proposal that keeps the new skill list.
- Only regular files inside `self/` are saved, never links. Limits for a skill: 5 MiB per file, 20 MiB in total. Over the limit, or if saving fails, keep the working copy and report its path.
- The result is one `agent_files.synced` event in the existing event log. A reloaded chat rebuilds it from there, as it does for tool calls. No new table.
- The prompt names the items that were not saved last turn in this chat, and the drafts that exist.
- At startup, save what a crash left behind, with the rules for a failed turn. Log older copies that have no `base/` and leave them alone.
- After a turn, commit what changed under `wiki/`, and refresh the search index if there was something to commit.

Event data:

```json
{ "agent_id": "ada", "items": [
  { "kind": "memory", "action": "saved", "path": "memory/clients.md" },
  { "kind": "skill", "action": "added", "path": "skills/invoice-check" },
  { "kind": "skill", "action": "not_saved", "path": "skills/reports",
    "reason": "Another skill already has this name.",
    "draft": "agents/ada/drafts/skills/reports" } ] }
```

`kind`: `memory`, `skill`, `identity`, `other`. `action`: `added`, `saved`, `deleted`, `unassigned`, `proposed`, `not_saved`.

**Accept:** an agent can write memory, propose an identity change, and create and edit a skill with scripts, using only files. The result shows in chat.

### Step 1 · Behavioural names everywhere (F1, F11) — S/M

Mechanical, no behaviour change, and removes the noise that hides everything else. First of the refactor steps, so later PRs touch well-named files.

**1a. Migrations.** Files are named `<UTC YYYYMMDDHHMM>_<what_it_does>.sql`, after the time they were created. Running numbers collide when two people each add a migration; timestamps rarely do, and they still sort. The database records each applied migration by name in `schema_migrations`, so a migration merged late still runs. **Do not squash, rename or edit an applied migration**: an installer shipped, so databases at `user_version` 1–11 exist.

| Before | Now |
|---|---|
| `0001_init.sql` | `202612191209_conversations_runs_and_event_log.sql` |
| `0002_phase2_spaces.sql` | `202612191313_space_registry_and_project_bindings.sql` |
| `0003_phase4_runtime.sql` | `202612191339_credentials_and_usage_records.sql` |
| `0004_phase5_proposals.sql` | `202612191426_proposals.sql` |
| `0005_phase6_plans.sql` | `202612191617_plan_runs_nodes_and_attempts.sql` |
| `0006_phase6_schedule.sql` | `202612191639_plan_multi_attempt_and_fair_claiming.sql` |
| `0007_phase6_revise.sql` | `202612191651_plan_revisions.sql` |
| `0008_phase6_git.sql` | `202612191703_git_leases_checkouts_and_deferred_turns.sql` |
| `0009_phase6_resume.sql` | `202612191706_plan_notification_resume_tracking.sql` |
| `0010_phase5_notices.sql` | `202612191754_proposal_notices.sql` |
| `0011_merge_duplicate_agent_rows.sql` | `202612201355_merge_duplicate_agent_rows.sql` |

- [x] Rename the files, with the UTC time of the commit that added each one. Strip file names and "Phase N" from the SQL header comments.
- [x] `build.rs` embeds every file in the folder, in filename order, and fails the build for a bad file name. Adding a migration means adding one file.
- [x] One loop applies each missing migration in its own transaction, together with its `schema_migrations` row.
- [x] Databases that track `user_version` get their first N migrations recorded on the first open, from a fixed list of the 11 old numbers. `user_version` stays at 11 from then on, so an older build does not run them again.
- [x] New migration `<timestamp>_drop_unused_wiki_and_checkpoint_tables.sql` dropping `git_checkpoints`, `wiki_notes`, `wiki_links`, `wiki_index_state`. `git_leases`, `git_checkouts` and `git_deferred` stay: no code touches them, but a database from before step B may hold the only record of a copy with unmerged work (first four verified unreferenced; the wiki index lives in its own `wiki-index/` FTS database). Add as a *new* migration, never edit history.
- [x] Guard tests (`storage/sqlite/migrations_tests.rs`): a database at each `user_version` from 1 to 11 upgrades to the same schema as a fresh one; a late-merged migration runs; a failing one leaves no trace and is retried; a second open changes nothing. There is no stored schema snapshot, because two branches that each add a migration would conflict in it.

**1b. Integration tests** (`apps/server/tests/`). Name by subject; keep one file per capability.

| Now | Proposed |
|---|---|
| `phase2_http.rs` | `http_space_lifecycle.rs` (reopen/move/clone/conflict/wiki over HTTP) |
| `phase2_spaces.rs` | `space_registry.rs` |
| `phase2_wiki.rs` | `wiki_index_and_links.rs` |
| `phase3_profiles.rs` | `agent_profile_sharing.rs` |
| `phase4_broker.rs` | `credential_broker_and_secrets.rs` |
| `phase4_dogfood.rs` | `credentials_git_auth_and_usage_dedupe.rs` |
| `phase5_proposals.rs` | `proposals.rs` |
| `phase6_create_agent.rs` | `specialist_agent_creation.rs` |
| `phase6_guidance.rs` | `dispatch_confirmation_guidance.rs` |
| `phase6_plan_parser.rs` | `plan_markdown_parser.rs` |
| `phase6_resume.rs` | `plan_parent_resume.rs` |
| `phase6_revise.rs` | `plan_live_revision.rs` |
| `phase6_schedule.rs` | `plan_scheduler.rs` |
| `phase6_spawn.rs` | `plan_dispatch.rs` |
| `phase7_acp.rs` | `acp_vendor_runtime.rs` |
| `phase8_overview.rs` | `usage_overview.rs` |
| `probe_boundaries.rs` | `sandbox_boundaries_live.rs` (live/ignored) |
| `api_tests.rs`, `storage_abstraction.rs`, `disk_resume.rs`, `cli.rs`, `live_docker.rs` | keep; rename `live_docker.rs` → `live_runtime_docker.rs` for symmetry |

- [x] Rename test **functions** (`phase2_gate_reopen_move_clone_…` → `reopen_move_clone_external_edit_conflict_and_wiki`, `phase4_contract_fixture_deserializes` → `credentials_contract_fixtures_deserialize`, `live_phase4_dogfood_…` → `live_project_edit_usage_dedupe_and_cleanup`).
- [x] Rename fixture strings/markers: `"Phase 6 Spawn"` → `"Plan Dispatch"`, `POLVO_PHASE1_NOTE_98341` → `POLVO_LIVE_NOTE_98341`, etc.
- [x] `disk_resume.rs`: `run_phase_1/2` means "two processes", not plan phases → `write_session` / `resume_session`.
- [x] Review each `#[test]` name while renaming: it should read as a sentence of behaviour (most already do).

**1c. Web e2e + comments.**
- [x] `phase3-characterization` → `backend-unavailable-screen`; `phase3-workspace` → `space-workspace-flow`; `phase5-proposals` → `proposal-cards`; `phase6-plan-progress` → `plan-progress`; `prototype` → merge into `backend-unavailable-screen` (it tests the same screen). Keep `live-*`.
- [x] Remove/reword `// Phase N` comments in `storage/sqlite/{credentials,spaces}.rs`, `types/{spaces,files}.rs`, `http/*`, `spaces/*`, `runtime/tools.rs`, `proposals/*`, web `api/{client,types}.ts`, `SettingsSpaceSection.tsx`, `chat.css`, `contracts/v1/CHANGES.md`.
- [x] `scripts/check.sh`: rename banner "fixture gate" → "verification".

**1d. Guardrail.** Add to `scripts/check.sh` (and so CI): fail if `git ls-files apps scripts contracts` has a path, or a non-doc line, matching `(?i)phase[ _-]?[0-9]`. Allow-list `docs/archive/**`. Prevents regression.

**Accept:** `git grep -niE 'phase[ _-]?[0-9]' -- apps scripts contracts .github` is empty; `cargo test -p polvo` and `npm run test:e2e` pass; schema snapshot test passes against an upgraded DB.

### Step 2 · One storage interface (F4) — M — done

- [x] Delete the forwarding methods in `storage/mod.rs` and the `.store()` calls. Callers use the store directly. The traits are gone too: SQLite was the only implementation.
- [x] Move record types out of `storage::sqlite::*`, and replace tuple results with named structs.
- [x] Delete `set_min_cursor_for_test`. The test that used it writes to its own database file.

**Accept:** one way to call storage; nothing outside `storage/` and `main.rs` names `sqlite`.

### Step 3 · One-way dependencies (F2, F3) — M — done

- [x] Move `spawn_runtime_turn` from `spaces` to `turns`. Plans get the end of a run through a callback passed in from `main`. A second callback lets an agent's plan tools reach plans, because the runtime sits below them.
- [x] Delete `plans/runtime_slot.rs`. Pass what it held through constructors.
- [x] Move `normalize_harness` out of `runtime::acp`, so `spaces` does not import `runtime`.
- [x] Add the dependency check to `scripts/check.sh`. It uses `proposals → wiki → spaces`, because `wiki` already uses `spaces`.

Two statics stay: the lock per space folder and the lock per git repo. They are keyed by path, so two servers on the same folder still share a lock.

**Accept:** no cycles and no process globals; two servers can run in one test process.

### Step 4 · One place that builds the app (F9) — M — done

- [x] One function builds `AppState`, used by `main.rs` and by tests. `main.rs` reads the model settings once. Left out: provider keys, sandbox paths, `POLVO_ACP_COMMAND` and `POLVO_WIKI_QMD` are still read where they are used.
- [x] One shared test fixture in `tests/support/` replaces the hand-built ones.

**Accept:** `AppState` is built in one place, and no test file has its own copy. The migration test and the ignored live tests keep their own setup.

### Step 5 · Types for ids and states (F6) — M/L — done

- [x] Enums for run, plan, step and attempt states, with one conversion to and from text in storage. The wire format does not change.

- [x] One type per id: `SpaceId`, `ThreadId`, `RunId`, `AgentId`, `PlanRunId`, `NodeId`, `AttemptId`, `ProposalId`, `RequestId`. The compiler then rejects swapped ids, which matters most when agents write the code.
- [x] Define them all with one small macro in `types/`. JSON and database values stay plain text, so no API change and no migration.
- [x] Turn text into an id once, where it enters: HTTP, the database, agent.yaml and tool input. Pass the type from there on.

The diff is wide but adds few lines. Do it as its own commits, with no other change mixed in.

**Accept:** no function takes one of these ids as `&str` or `String`, and state names appear as text only in the enums and in SQL. The contract examples pass unchanged.

### Step 6 · Plan rules out of the SQL (F5, F12) — M — done

- [x] Plain functions decide which steps are ready, when to retry, what a cancel stops and whether a revision is valid. Storage loads, calls them and writes, in one transaction.
- [x] Unit tests for those functions. The existing integration tests pass unchanged.

**Accept:** no retry or readiness rule lives in `storage/sqlite/plans_*.rs`.

### Step 7 · Thin HTTP handlers (F7, F8) — M — done

- [x] Check the login and load the space in one place, instead of in every handler. The login check now comes before the body is read: a bad body without a login gives 401, not 422.
- [x] One error type that turns into a response.
- [x] A test checks `contracts/v1/examples` against the TypeScript types. No code generation.

**Accept:** no handler checks the login itself or builds an error envelope by hand.

### Step 9 · SQLite on async threads (F10) — S — done

- [x] Measure first. If a normal write delays other requests noticeably, move the slow calls to `spawn_blocking`. Git checkpoints that wait for a lock do block for up to 0.8 s each: move those.

Database writes stay where they are: sending a message takes 0.3 ms. Git, file and health checks moved. Time of `GET /spaces` while other requests run (debug build, p95 / max):

| Load | Before | After |
|---|---|---|
| none | 1.6 / 3.6 ms | 1.6 / 4.2 ms |
| 8 chats sending | 12.9 / 20.4 ms | 13.8 / 23.8 ms |
| 8 file saves | 66.9 / 69.8 ms | 0.5 / 2.0 ms |
| 8 file saves, git lock held | 767.3 / 767.3 ms | 0.5 / 2.5 ms |
| 8 health checks | 394.6 / 413.9 ms | 42.7 / 131.4 ms |

### Step 10 · Web structure (F13) — M

- [x] Group the code by feature and fold back the files that were split only for size. `SpaceApp` passes each part its own state, not one object with everything. Styles sit with their feature.
- [x] Limit each file to 800 lines, with no limit per function. No check on imports between domains: chat shows plans, wiki links and proposals, so those imports are intended.
- [x] Delete the mock credential form. The agent editor saves credentials to the server.
- [x] Enforce the project rule: `ui/controls.test.ts` fails on a raw `<button>`, `<input>`, `<textarea>`, `<select>` or `<label>` outside `ui/`. It runs in `test:unit`, so `check.sh` needs no change. Scrollbars need no check: `shell.css` styles every scroll area, and this repo has no `custom-scrollbar` class.

### Step 11 · Docs hygiene (F14) — S — done

- [x] Move `docs/plans/initial-plan*.md`, `implementation-handoff.md`, and `docs/evidence/phase-*` to `docs/archive/initial-build/` with a README stating "historical; not the runbook". This is the one place phase numbers may remain (guardrail allow-list in 1d).
- [x] Add `docs/architecture.md`: the diagram and context table from §1, the dependency rule, "where does X go" examples, how to add an endpoint/migration/test. Link from `docs/README.md` and the root `README.md`.
- [x] Migration policy in `docs/dev/local.md`: name by *what changes*, never edit applied files, new file per change, never reference plan/phase/ticket.
- [x] Remove the stale statement in the handoff ("no Rust service"); archived docs get a banner linking to current docs.

## 3 · Sequencing

A → B → C → 1 → 2 → 3 → 4 → 5 → 6 → 7 → 9, with 10 and 11 beside them. All of it is one pull request for issue #1, with commits that each pass the checks.

## 4 · Risks and decisions

| Item | Risk | Mitigation / decision needed |
|---|---|---|
| Renaming migrations | Old databases store only a number. A wrong mapping from number to name would skip a migration or run one twice. | A fixed list maps 1–11 to names; tests upgrade from each version (1a). Never rename a file after it is merged. **Decision: keep them all, do not squash.** |
| Migrations that run out of order | A migration merged late runs after newer ones on existing databases, but before them on fresh ones. | Each migration must not depend on an unmerged one. If two touch the same table, rename the unmerged file with a new timestamp. |
| Dropping unused tables | Someone may rely on them out of band. | Verified no references in `src/`; ship as a new migration, easy to revert by another migration. |
| Moving rules out of SQL | Subtle concurrency semantics (once-only claims) could regress. | Atomicity stays in one adapter transaction; existing integration tests (`plan_scheduler`, `plan_live_revision`, `plan_parent_resume`) are the regression net and must pass unmodified. |

## 5 · Done when

- No plan or phase wording in names or code outside `docs/archive/`, and a check keeps it that way.
- Dependencies go one way, and a check keeps it that way.
- `AppState` is built in one place, with no process globals.
- Plan rules have unit tests that need no database.
- `docs/architecture.md` says where code goes, and matches the code.
- An existing database still opens.
