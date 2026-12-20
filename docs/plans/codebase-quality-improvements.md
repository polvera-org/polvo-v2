# Codebase quality improvements

Status: in progress · Tracks: issue #1 · Scope: `apps/server` (Rust), `apps/web` (TS), tests, migrations, docs · Lens: hexagonal architecture + DDD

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
| F16 | **Tools duplicate the filesystem.** | 12 Polvo tools; 6 of them write or read files the agent can already reach. `proposals/workcopy.rs` already saves memory edits and turns identity edits into proposals after a turn. Tool schemas (`crab/context.rs`) and handlers (`runtime/tools.rs`) live apart, which is how `create_skill` ended up advertising `content` and requiring `body`. |

**What is already good (keep):** `Runtime` and storage as traits; contract examples in `contracts/v1/` deserialised by both sides' tests; path confinement in `spaces/fs.rs`; secrets never in Git; durable once-only semantics (operation ids, request ids) with real tests.

## 1 · Target architecture (north star)

Dependencies point inward only. Enforced first by a script, then by crate boundaries (step 8).

```
        ┌────────────────────────── bin: polvo (composition root) ───────────────────────────┐
        │  config · wiring · startup reconciliation                                           │
        └───────┬───────────────────────────┬──────────────────────────────┬──────────────────┘
   driving adapters                  application                      driven adapters
   ───────────────                   ───────────                      ───────────────
   http (axum, SSE, static)   →   use cases / services  ←  sqlite store (rusqlite, migrations)
   cli                            RunSupervisor             runtime: crab (Sandcrab), acp, scripted
                                  PlanService               git (process), qmd/wiki index
                                  ProposalService           broker/secret store, oauth
                                  SpaceService …            filesystem (space repo, work copies)
                                         │  uses
                                         ▼
                                  ports (traits): Stores · Runtime · Clock · IdGen · GitPort · WikiIndex …
                                         │
                                         ▼
                                  domain (pure, no I/O, no serde-wire): ids, Space, Thread/Run,
                                  PlanRun/PlanGraph + state machine, Proposal, Usage, events
```

Bounded contexts (today's modules map almost 1:1, they just need explicit seams):

| Context | Owns | Talks to others via |
|---|---|---|
| **Conversation** | threads, messages, runs, event log (cursor), commands (idempotency) | emits `RunFinished` event |
| **Space** | space registry, agents, profile links, project bindings, space schema (YAML) | read-only queries |
| **Planning** | plan runs, nodes, attempts, notifications, revisions, scheduling | `RunFinished` in; `StartTurn` port out |
| **Change control** | proposals, notices, work copies, memory | `Space` queries; `RunFinished` |
| **Source control** | checkpoint commits of the space repo | `RunFinished` in |
| **Access** | auth sessions, provider accounts, service credentials, broker, oauth | ports only |
| **Usage** | deduped usage records, summaries | `UsageRecorded` in |
| **Knowledge** | wiki links, FTS index | `WikiIndex` port |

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

### Step C · Files first, fewer agent tools (F16) — M

Rule: if it changes what something *is*, it is a file. If it makes something *happen now*, it is a tool.

- [ ] Keep `create_agent`, `submit_plan`, `delegate_task`, `revise_plan`, `wiki_search`. Retire the other seven. `list_agents` becomes a team list in the main agent's prompt.
- [ ] Extend the after-turn sync with skills: a new `self/skills/<name>/` folder (with scripts and references) moves to the shared catalog and is assigned to the agent, with no approval. Edits to assigned skills go back to the catalog.
- [ ] Never overwrite a skill of the same name, and never lose concurrent edits: keep the draft and report it.
- [ ] Deleting a memory file works. Deleting a skill folder only unassigns it.
- [ ] Show each result in chat and tell the agent on its next turn. Pick up edits left by a crash on restart.
- [ ] Refresh the wiki index after a turn that changed the wiki.
- [ ] Define each tool once: schema and handler together, with a test that calls every tool using its own schema.

**Accept:** an agent can write memory, propose an identity change, and create and edit a skill with scripts, using only files.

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
- [ ] New migration `<timestamp>_drop_unused_wiki_and_checkpoint_tables.sql` dropping `git_checkpoints`, `wiki_notes`, `wiki_links`, `wiki_index_state`, and the git lease and deferred-turn tables left unused by step B (first four verified unreferenced; the wiki index lives in its own `wiki-index/` FTS database). Add as a *new* migration, never edit history.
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

- [ ] Rename test **functions** (`phase2_gate_reopen_move_clone_…` → `reopen_move_clone_and_external_edit_conflict_roundtrip`, `phase4_contract_fixture_deserializes` → `credentials_contract_fixtures_deserialize`, `live_phase4_dogfood_…` → `live_project_edit_usage_dedupe_and_cleanup`).
- [ ] Rename fixture strings/markers: `"Phase 6 Spawn"` → `"Plan Dispatch"`, `POLVO_PHASE1_NOTE_98341` → `POLVO_LIVE_NOTE_98341`, etc.
- [ ] `disk_resume.rs`: `run_phase_1/2` means "two processes", not plan phases → `write_session` / `resume_session`.
- [ ] Review each `#[test]` name while renaming: it should read as a sentence of behaviour (most already do).

**1c. Web e2e + comments.**
- [ ] `phase3-characterization` → `backend-unavailable-screen`; `phase3-workspace` → `space-workspace-flow`; `phase5-proposals` → `proposal-cards`; `phase6-plan-progress` → `plan-progress`; `prototype` → merge into `backend-unavailable-screen` (it tests the same screen). Keep `live-*`.
- [ ] Remove/reword `// Phase N` comments in `storage/sqlite/{credentials,spaces}.rs`, `types/{spaces,files}.rs`, `http/*`, `spaces/*`, `runtime/tools.rs`, `proposals/*`, web `api/{client,types}.ts`, `SettingsSpaceSection.tsx`, `chat.css`, `contracts/v1/CHANGES.md`.
- [ ] `scripts/check.sh`: rename banner "fixture gate" → "verification".

**1d. Guardrail.** Add to `scripts/check.sh` (and so CI): fail if `git ls-files apps scripts contracts` has a path, or a non-doc line, matching `(?i)phase[ _-]?[0-9]`. Allow-list `docs/archive/**`. Prevents regression.

**Accept:** `git grep -niE 'phase[ _-]?[0-9]' -- apps scripts contracts .github` is empty; `cargo test -p polvo` and `npm run test:e2e` pass; schema snapshot test passes against an upgraded DB.

### Step 2 · Kill the facade; fix the storage port (F4, F6 part) — M

Why second: it touches every call site once, and every later step is simpler with honest ports.

- [ ] Delete `Storage` delegation methods. `Storage` becomes a thin `Clone` newtype around `Arc<dyn PolvoStore>` (or drop it and pass `Arc<dyn PolvoStore>`); remove `.store()`. 78 call sites collapse to direct trait calls.
- [ ] Split by context so consumers depend on the narrow port they use: `ConversationStore`, `SpaceStore`, `PlanStore`, `ProposalStore`, `CredentialStore`, `UsageStore`, `AuthStore`. Functions take `&dyn PlanStore`, not the whole store. (`PolvoStore` stays as the umbrella the adapter implements.)
- [ ] Move `AgentLink` (and other row/record structs) from `storage::sqlite::*` into the owning context; the trait module must not name `sqlite`.
- [ ] Replace tuple returns with named structs (`ProjectBinding { id, alias, local_path, kind }`, `StoredProviderSecret`, `ServiceSecret`, `GitAuthSecret`).
- [ ] Remove `set_min_cursor_for_test` from the trait; expose it on `SqliteStore` only (tests construct it concretely) or via a `#[cfg(test)]`/`test-support` extension trait.
- [ ] `clear_agent_native_sessions` (loop in the facade) becomes a real store method (one SQL statement).

**Accept:** `rg 'sqlite' apps/server/src --glob '!storage/sqlite/**' --glob '!main.rs'` returns only `use` lines for `SqliteStore` construction in the composition root; no `.store()`.

### Step 3 · Break the cycles: introduce the application layer (F2, F3) — L

Highest *architectural* leverage; it is what makes steps 4–8 possible.

- [ ] **Extract `RunSupervisor`** from `spaces::spawn_runtime_turn` into `app/run_supervisor.rs`. It owns: runtime → event persistence → hub publish. It does **not** know about git or plans.
- [ ] **Introduce a run-lifecycle port:** `trait RunObserver { async fn on_run_finished(&self, ev: &RunFinished) }`. `PlanService`, the after-turn file sync (step C), and later `Usage` implement it; the composition root registers them. This replaces the hard-coded calls at the end of `spawn_runtime_turn`.
- [ ] **Introduce a `TurnLauncher` port** (`fn start_turn(&self, TurnRequest)`) implemented by `RunSupervisor`. `plans::launch/resume` call the port instead of `crate::spaces::spawn_runtime_turn` / `Runtime` directly. This removes `plans → runtime` and `spaces → plans`.
- [ ] **Delete `plans/runtime_slot.rs`.** `plan_tools`, `tools_bridge`, `crab/session.rs` receive an `Arc<dyn PlanDispatcher>` (+ `EventPublisher`) through their constructor (`CrabRuntimeServices` already carries the other services; add it there). Order the construction in `main` so there is no chicken-and-egg: build `RunSupervisor` → `PlanService` → tools → runtime, with the late-bound edge being a single `OnceCell` *inside* the composition root, not a process global.
- [ ] Move `normalize_harness` out of `runtime::acp` into the `Space` domain (used by space schema validation: this is the `spaces → runtime` edge).
- [ ] Add `scripts/check-layering.sh` (a few `rg` rules) to CI: forbidden edges list (e.g. `storage|types|events` import nothing from other modules; `http` imports no `rusqlite`; `plans`/`proposals`/`spaces` import no `runtime` or `http`; no cycles between top-level modules). Turns the diagram into a failing check until crates make it a compile error.

**Accept:** `plans`, `spaces`, `proposals` no longer import `runtime` or each other except through ports; no `static`/`OnceLock` outside `main`; two independent app instances can coexist in one test process.

### Step 4 · Composition root + testkit (F9) — M

Cheap once step 3 exists; large payoff for test speed of writing and for onboarding.

- [ ] `polvo::bootstrap::build(AppConfig) -> App` (storage, hub, secrets, broker, tools bridge, runtime choice, supervisor, services, startup reconciliation) used by `main.rs` and tests. `main.rs` shrinks to: parse CLI → `AppConfig` → `build` → serve.
- [ ] `AppConfig` parsed once from CLI+env (replace 12 scattered `env::var` in `oauth/cli`, `crab/{mod,sandbox}`, `acp/runtime`, `wiki/index`, `http/health`). Everything below receives config explicitly.
- [ ] Move startup work out of `main`: interrupted-run/plan/git reconciliation and the sandbox mount allow-list computation become `app::startup` functions with tests.
- [ ] `tests/support/` (`mod support;`): `TestApp::builder().with_scripted_runtime(delay).with_space("…").with_agent(…).build()`, plus `request()` helper and `wait_until`. Replace the ≥9 hand-rolled `Fixture`/`Harness`/`bootstrap` copies (~80–100 lines each).
- [ ] Inject `Clock` and `IdGenerator` ports (today `now_rfc3339()`/`Uuid::new_v4()` are called inline) so tests stop sleeping/polling for ordering.

**Accept:** one place constructs `AppState`; adding a service means editing `bootstrap.rs` only; each integration test file loses its fixture block.

### Step 5 · Typed domain: ids, states, events (F6) — M/L

Do per context, starting with Planning (most states, most bugs possible).

- [ ] Newtype ids: `SpaceId`, `ThreadId`, `RunId`, `AgentId`, `PlanRunId`, `NodeId`, `AttemptId`, `ProposalId`, `RequestId`. `#[serde(transparent)]` keeps the wire format byte-identical. Compiler now rejects `(thread_id, run_id)` swaps in the 519 signatures. Introduce at the port boundary first, then outward; use `From<&str>`/`AsRef<str>` to keep the diff reviewable.
- [ ] Enums with `FromStr`/`as_str` for persisted states: `RunStatus`, `PlanRunState`, `PlanNodeState`, `AttemptState`, `ProposalState` (exists), `OwnerKind`, `MessageRole`. SQL keeps TEXT; conversion lives in the adapter. An unknown value becomes an error, not a silent branch.
- [ ] `RuntimeEvent` becomes the single internal event vocabulary; the persisted/wire `EventEnvelope.kind` strings (`"tool.started"`…) are produced in exactly one mapper (`event_kind()`), not inline in the supervisor.

**Accept:** `rg '"(queued|running|succeeded|failed|cancelled|held|released|ready|blocked|interrupted)"' apps/server/src` hits only the enum `as_str`/`FromStr` impls and SQL text.

### Step 6 · Pull domain rules out of the SQL adapter (F5, F12) — L

Highest *testability* leverage; do after step 5 so the state types exist.

- [ ] `planning::domain::PlanGraph` / `PlanRun`: pure types and functions for readiness (`ready_nodes`), fair selection across runs, attempt limits (`MAX_PLAN_ATTEMPTS`), cancel cascade, retry eligibility, revision validation (`validate`, `flow` already partly pure). Input: current snapshot; output: a *decision* (`Claim(nodes)`, `Finish{…}`, `Revise{added, removed}`).
- [ ] Adapter methods become "load snapshot → apply decision in one transaction (with revision check) → return". Keep the once-only semantics by keeping the write in a single SQL transaction; the *rule* moves, the *atomicity* stays in the adapter.
- [ ] Same treatment, smaller, for `proposals::classify`.
- [ ] Unit tests (no DB, no HTTP, no tokio) for: diamond/fan-in readiness, failure propagation, retry limit boundary, fair claim across two runs, revise rejecting a running node, cancel idempotency. Property test on graph acyclicity.
- [ ] Keep the existing integration tests unchanged as the safety net; they should pass untouched.

**Accept:** `storage/sqlite/plans_*.rs` contain no `if attempts >= …`-style policy; new unit tests cover each rule; `plans_finish.rs`/`plans_revise.rs` shrink by roughly half.

### Step 7 · Thin, uniform HTTP layer + separate wire DTOs (F7, F8) — M/L

- [ ] axum extractors: `Authenticated` (principal), `SpaceCtx { space, root }` (does `load_space_root`), `Json<T>` rejection mapped to the API envelope. Delete the 47 + 32 manual calls. Note `api_security_middleware` already checks host/origin; move the bearer check there or into `Authenticated`.
- [ ] One `ApiError` enum implementing `IntoResponse`; `From<StorageError>`, `From<SpaceFsError>`, `From<PlanError>`… Handlers return `Result<Json<T>, ApiError>`. Removes the repeated `error_response(StatusCode::…, ApiErrorEnvelope::new(…))` blocks and the `too_many_arguments` handlers.
- [ ] Domain services return typed errors (`thiserror` enums per context) instead of `anyhow` + string matching; the HTTP mapping is one table.
- [ ] Move logic out of handlers into services: default-dispatcher resolution and list filter/sort/limit (`http/plans.rs`), command idempotency + spawn (`threads.rs`), file save conflict handling.
- [ ] Split `types/` into `contract/` (serde wire DTOs for `/api/v1`, versioned, covered by `contracts/v1/examples`) and per-context `domain/` types. Persistence records (`NewPlanRun`, `NewProposal`…) live next to their port. No `serde` derive on domain entities unless they are the wire type by design.
- [ ] Frontend contract: generate `apps/web/src/api/*Types.ts` from the Rust `contract` module (e.g. `ts-rs`/`specta`) **or**, cheaper, a CI test that every `contracts/v1/examples/*.json` type-checks against the TS types. Pick one; today drift is only caught by manual review.

**Accept:** a typical handler is ≤ 15 lines; no handler imports `rusqlite`, `crate::storage::sqlite`, or builds an `ApiErrorEnvelope`; adding an endpoint touches contract + service + one route line.

### Step 8 · Make the layering a compile error: split the crate (F2) — L

Only after steps 3, 5 and 7, otherwise the split just freezes the cycles.

```
crates/
  polvo-domain/        ids, entities, state machines, domain events, errors   (no tokio/axum/rusqlite)
  polvo-app/           ports (traits) + services/use cases                    (depends: domain)
  polvo-store-sqlite/  rusqlite adapter + migrations                          (depends: app, domain)
  polvo-runtime/       crab (Sandcrab), acp, scripted                         (depends: app, domain)
  polvo-infra/         git process, qmd/wiki index, broker/secrets, oauth     (depends: app, domain)
  polvo-http/          axum router, extractors, contract DTOs, static assets  (depends: app, domain)
apps/server            bin: composition root only
```

- [ ] Move one crate at a time in dependency order (domain → app → store → runtime/infra → http); keep `cargo test --workspace` green after each.
- [ ] Sandcrab types (`MountRoot`, `MountMode`) stay inside `polvo-runtime`; `main` builds mounts through a runtime-owned `SandboxPolicy` so the pin is isolated in one crate (the `check.sh` host-sandbox/guest checks then target that crate).
- [ ] Payoff: incremental builds (touching a handler no longer recompiles the runtime), enforced dependency rule, a Postgres adapter becomes a new crate instead of a refactor.

**Accept:** `cargo tree` shows no `rusqlite`/`axum`/`sandcrab` under `polvo-domain` or `polvo-app`.

### Step 9 · Async-safe persistence (F10) — M

- [ ] Wrap store calls from async code in `spawn_blocking`, **or** (better) give the SQLite adapter a dedicated writer thread fed by a channel plus a small read-connection pool (WAL already enabled). Keep the `ConversationStore` etc. trait sync or make it `async` consistently, decided once.
- [ ] Add a regression test: a slow transaction does not delay an SSE heartbeat.
- [ ] Put the wiki FTS index (`wiki/index.rs`, direct rusqlite) behind a `WikiIndex` port; `wiki` is then testable with an in-memory fake and no longer an extra SQLite consumer outside `storage`.

### Step 10 · Web structure (F13) — M

- [ ] Replace size-driven splits with responsibility-driven modules. Candidates: fold `reducer-thread-*.ts` into `reducer.ts` + one `threadEvents/` folder keyed by event kind; merge `SpaceAppWorkspaceShell{,.types,Props}` and `SpaceAppView{,.types}`; fold single-use `*.types.ts` into their component file; `AgentEditor*` sections into `settings/agent-editor/`.
- [ ] Keep the size lint, but raise the limits or make them warnings; add an architecture lint instead: `domains/*` may import `shared/`, `api/`, `character/`; never each other (route through `app/`).
- [ ] Rename `credentialsMockSecret.tsx` (it is a masked-secret display, not a mock) and audit other `mock` identifiers left from the prototype.
- [ ] Enforce the project rule (never raw `<select>`/default scrollbars): add a lint/grep check to `check.sh` for `<select`, `overflow:` without `custom-scrollbar`.

### Step 11 · Docs hygiene (F14) — S

- [ ] Move `docs/plans/initial-plan*.md`, `implementation-handoff.md`, and `docs/evidence/phase-*` to `docs/archive/initial-build/` with a README stating "historical; not the runbook". This is the one place phase numbers may remain (guardrail allow-list in 1d).
- [ ] Add `docs/architecture.md`: the diagram and context table from §1, the dependency rule, "where does X go" examples, how to add an endpoint/migration/test. Link from `docs/README.md` and the root `README.md`.
- [x] Migration policy in `docs/dev/local.md`: name by *what changes*, never edit applied files, new file per change, never reference plan/phase/ticket.
- [ ] Remove the stale statement in the handoff ("no Rust service"); archived docs get a banner linking to current docs.

## 3 · Sequencing

```
A bugs ──> B remove clones ──> C files first ──> steps below

1 names/migrations ─┬─> 2 storage ports ──> 3 app layer ──┬─> 4 bootstrap+testkit
(after C)           │                                     ├─> 5 typed domain ──> 6 domain rules out of SQL
                    └─> 11 docs (parallel)                └─> 7 http + contract ──────────┐
                                                                                          v
                         9 async persistence (after 2)      10 web (independent)     8 crate split
```

Steps 1, 10, 11 are independent of the Rust refactors and can run in parallel with them. Steps 2→3→4 are the spine; 5/6/7 can be done by different people once 3 lands (disjoint files: domain types / adapters / http).

Suggested PRs: one each for A, B and C; then Step 1a+1b+1d (rename migrations/tests + guard); Step 1c + 11 (e2e/comments/docs); Step 2 (facade removal).

## 4 · Risks and decisions

| Item | Risk | Mitigation / decision needed |
|---|---|---|
| Renaming migrations | Old databases store only a number. A wrong mapping from number to name would skip a migration or run one twice. | A fixed list maps 1–11 to names; tests upgrade from each version (1a). Never rename a file after it is merged. **Decision: keep them all, do not squash.** |
| Migrations that run out of order | A migration merged late runs after newer ones on existing databases, but before them on fresh ones. | Each migration must not depend on an unmerged one. If two touch the same table, rename the unmerged file with a new timestamp. |
| Dropping unused tables | Someone may rely on them out of band. | Verified no references in `src/`; ship as a new migration, easy to revert by another migration. |
| Newtype ids | Large diff. | Do per-context; wire format unchanged (`transparent`); compiler-driven. |
| Moving rules out of SQL | Subtle concurrency semantics (once-only claims) could regress. | Atomicity stays in one adapter transaction; existing integration tests (`plan_scheduler`, `plan_live_revision`, `plan_parent_resume`) are the regression net and must pass unmodified. |
| Crate split | Build/CI churn; Sandcrab git pin and `check.sh` assertions reference `-p polvo`. | Do last; update `check.sh` to `--workspace`; keep the pin in one crate. |
| TS type generation | New tool in CI. | **Decision:** generate (`ts-rs`/`specta`) vs example-conformance test. Recommend conformance test first (no new codegen), generate later if drift appears. |
| Async persistence model | Changing sync traits to async touches every call site. | Decide at Step 2 (while the traits are being reshaped anyway) to avoid doing it twice. |

## 5 · Definition of done for the whole plan

- No "phase"/plan-history wording in names or code outside `docs/archive/`; enforced in CI.
- No module cycles; layering enforced by compiler (crates) and, until then, by `scripts/check-layering.sh`.
- No process-global mutable state; `AppState` built in one place.
- Ids and states are types; domain rules have unit tests that do not need SQLite or HTTP.
- Handlers are thin; wire contract is separate from domain types and verified against both server and web.
- `docs/architecture.md` explains where code goes, and matches the code.
