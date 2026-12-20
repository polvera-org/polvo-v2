> Historical build record, not the runbook. For current docs see [docs/README.md](../../../../README.md).

# Phase 4 Exit Gate Evidence

Recorded: 2026-12-19  
Head before Phase 4 commit: `5524d3d`

## Summary of Phase 4 Deliverables

1. **Encrypted Local Credential Store & Provider Accounts (`apps/server/migrations/0003_phase4_runtime.sql`, `apps/server/src/broker/secrets.rs`, `apps/server/src/runtime/providers.rs`, `apps/server/src/http/phase4.rs`)**
   - AES-256-GCM host-local encryption with `0600`-permissioned `secret.key` outside Git spaces.
   - Multi-provider client factory (`subq`, `openrouter`, `opencode_go`, `openai`, `chatgpt_siwc` via explicit `SiwcAuth::new(path, Issuer::openai())` path — never relying on `SANDCRAB_STATE_DIR` or silent fallback).
   - Named provider accounts CRUD (`/api/v1/credentials/providers`); raw secrets never echoed in HTTP responses, logs, or UI payloads.

2. **Isolated Credential Broker (`apps/server/src/broker/proxy.rs`)**
   - Dedicated loopback TCP listener separate from control plane `/api/v1/*`.
   - Exact HTTPS/loopback origin validation (`origin_matches`), `reqwest::redirect::Policy::none()` (blocks credential-forwarding redirects), `bearer` / `api_key_header` / `basic` injection, TTL expiration, and immediate `revoke_credential` / `revoke_run` on delete or teardown.

3. **Space Git Auth (`apps/server/src/broker/proxy.rs`, `apps/server/src/http/phase4.rs`)**
   - Separate Space Git PAT storage (`/api/v1/spaces/{id}/git-auth`) independent of per-agent service credentials.
   - Isolated `git-credential-polvo` helper script generator (never embeds PATs in URLs, env, tracked config, or logs).

4. **Scoped Caller Tools (`apps/server/src/runtime/tools.rs`)**
   - `write_memory` (direct `MEMORY.md` / `memory/` writes without approval, root-confined).
   - `create_skill` (self-assigns only to calling agent, rejects overwrites and path traversal, sibling agents unaffected).
   - `wiki_search` / `wiki_read` (root-confined shared wiki access).
   - `edit_soul` / `edit_agent_config` (explicitly refused until Phase 5 proposals — never fake success).

5. **Billing-Deduplicated Usage Recording (`apps/server/src/runtime/live.rs`, `apps/server/src/spaces/mod.rs`, `apps/server/src/storage/mod.rs`)**
   - Ingests `EventKind::Usage` once per model response (`dedupe_key = "{run_id}:resp:{seq}"`), never double-counting `TurnFinished.usage`.
   - Preserves `input_tokens`, `output_tokens`, `cache_read_tokens`, `cache_write_tokens`, optional `cost_nanousd` with `cost_provenance`, and exposes `/api/v1/spaces/{id}/usage`.
   - Contract fixture `contracts/v1/examples/usage.summary.json` verified.

## Verification Evidence

### Fixture / Offline Checks (PASS)
- `./scripts/check.sh --skip-install` — **PASS**
  - `npm run build` (`tsc --noEmit && vite build apps/web`): **PASS**
  - `cargo test -p polvo`: **21 passed, 0 failed** (`api_tests` 6/6, `disk_resume` 1/1, `phase2_http` 2/2, `phase2_spaces` 5/5, `phase2_wiki` 2/2, `phase4_broker` 3/3, `phase4_dogfood` 2/2)
  - `npm run test:unit`: **14 passed, 0 failed**
  - `npm run test:e2e`: **13 passed, 0 failed, 1 skipped** (`live-subq.spec.ts` opt-in)
- Secret scan over working diff: **ZERO_SECRET_MATCHES**

### Live Docker + SubQ Checks (PASS)
- `cargo test -p polvo --test phase4_dogfood live_phase4_dogfood -- --ignored --test-threads=1` — **1 passed (5.81s)**
  - Bootstrapped Git space with RO `skills/` + RW project, executed real Sandcrab Docker + SubQ turn, verified host project file edit (`DOGFOOD-P4-OK`), verified billing-deduplicated `UsageRecord` persistence and idempotency.
- `cargo test -p polvo --test live_docker -- --ignored --test-threads=1` — **4 passed (34.71s)**
  - `a_and_e_write_resume_read_and_usage`, `b_readonly_fixture_write_refused`, `c_cancel_mid_turn_cleans_up_container`, `d_docker_kill_reports_sandbox_lost`.
- `cargo build --release -p polvo && POLVO_LIVE=1 npx playwright test apps/web/e2e/live-subq.spec.ts` — **1 passed (5.2s)**
  - End-to-end browser pairing, real SubQ + Docker turn creating `note.md`, mid-stream SSE abort & reconnect with zero duplicate answers.
- Container leak check: zero new leaked `sandcrab-*` containers created by our test runs.

### Not Run / Deferred to Subsequent Phases
- Live disposable Git remote push/merge with restricted PAT & protected branch (requires external Git host repo + restricted PAT).
- Live interactive browser OAuth sign-in flows for ChatGPT / Claude / Google Antigravity (native harnesses scheduled in Phase 7).
- Proposals workflow for non-memory identity edits (Phase 5).
