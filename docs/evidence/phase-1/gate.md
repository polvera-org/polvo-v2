# Phase 1 Gate Record

Each check records the revision, host, dependency versions, exact command, expected vs observed result, and classification: **fixture**, **live**, **blocked**, or **not run**.

## Environment Baseline

- **Date:** 2026-12-19
- **Repository:** `/Users/nicolas/workspace/code/polvera-org/polvo-v2`
- **Base revision:** `68784b7` (`main`, 3 commits ahead of origin)
- **Host:** macOS `arm64` (Apple Silicon), CLT `/Library/Developer/CommandLineTools`
- **Node:** `v22.19.0`
- **Rust:** `stable` / `1.100.1` (`aarch64-apple-darwin`)
- **Docker:** Docker Desktop `29.1.3` (`linux/aarch64`)
- **Sandcrab pin:** `d616b4c06034d88e441772438627055faa7573aa` (`https://github.com/polvera-org/sandcrab`, Apache-2.0)

## Checks

| ID | Check | Kind | Revision | Host | Deps / Versions | Command | Expected | Observed | Status |
|---|---|---|---|---|---|---|---|---|---|
| 1.1.a | Baseline repo & web build | fixture | `68784b7` | macOS arm64 | Node v22.19.0, Vite 7.3.8, TS 5.9.3 | `git rev-parse --show-toplevel && git status -sb && npm ci && npm run build` | Repo root confirmed, clean tree, `npm ci && npm run build` exits 0 | Repo root `/Users/nicolas/workspace/code/polvera-org/polvo-v2`, clean (`main...origin/main [ahead 3]`); 207 packages installed, 0 vulns; `tsc --noEmit && vite build apps/web` built 4911 modules in 6.96s | pass |
| 1.1.b | Rights & licensing inventory | fixture | `68784b7` | macOS arm64 | see `rights.md` | inspect `package.json`, `node_modules/*/package.json`, `apps/web/src/character/LICENSE`, `../sandcrab/LICENSE`, vendor terms check | Direct deps, adapted assets, and vendor terms catalogued; open owner decision recorded | Catalogued in `docs/evidence/phase-1/rights.md` (incl. owner position & vendor terms check; awaiting Anthropic/Google email replies) | done (open owner decision) |
| 1.1.c | Rust server scaffold & embedded UI | fixture | TBD | macOS arm64 | Sandcrab `d616b4c`, Axum 0.8, rusqlite bundled | `cargo test -p polvo && cargo build --release -p polvo` | Builds cleanly without `host-sandbox` or `sandcrab-guest`, serves `apps/web/dist` | `cargo test -p polvo` 6/6 passed (0.11s); `host-sandbox` absent; `sandcrab-guest` absent; `npm run build` ok; release build embeds `apps/web/dist` and serves `GET /` 200, `0600` keys, safe `/api/v1/health` | pass |
| 1.1.d | Fresh checkout build (no `polvo-bot`) | fixture | `5e4d6cc` | macOS arm64 | Node v22.19.0, Rust 1.100.1 | `git clone . /tmp/polvo-p1/fresh && npm ci && npm run build && cargo build --release -p polvo` | Clean build with no sibling references | Exit 0: `npm ci` 2.55s, `npm run build` 10.80s (4911 modules), `cargo build --release -p polvo` 87.35s; `polvo-bot`, `host-sandbox`, `sandcrab-guest` absent | pass |
| 1.2.a | Sandcrab `review_session` example | fixture | `d616b4c` | macOS arm64 | Sandcrab `d616b4c` | `cargo run -p sandcrab-agent --example review_session` | Exits 0, proves scripted caller loop | Exit 0 (41s): `session 20261219-090149-a854a9: first turn answered one caller lookup; the resumed turn reused it.`; also `engine cancel` 8/8 ok and `docker_e2e -- --ignored` 2/2 ok (with `sandcrab/base:0.1.0-arm64` + `crabd` 0.4.2) | pass |
| 1.2.b | Scripted two-process disk resume | fixture | TBD | macOS arm64 | Sandcrab `d616b4c` | `cargo test -p polvo --test disk_resume` | Process 2 resumes process 1's `FileSessionStore` journal with matching history | Exit 0 (`0.11s`): `two_process_disk_resume` passed | pass |
| 1.2.c | Live Docker + SubQ guest turn | live | TBD | macOS arm64 | Docker 29.1.3 (`linux/aarch64`), SubQ `subq-savant-latest`, `sandcrab/base:0.1.0-arm64`, `crabd` sha12 `c55812c6a8c7`, SDK features `docker,libkrun` | `set -a; source ../.env; set +a; cargo test -p polvo --test live_docker -- --ignored --test-threads=1` | Guest writes `note.md`, host sees it, read back on turn 2, RO fixture denied, cancel + teardown clean, `docker kill` yields `sandbox_lost`, usage present | Exit 0 (4/4, `48.00s`): (a)/(e) write `12337ms` (`first_tool=bash`, `usage=2169/267`) + resumed read `2342ms`; (b) RO sentinel sha256 unchanged (`8320ms`); (c) cancel `cancelled` (`3685ms`); (d) `docker kill` -> `sandbox_lost` (`20933ms`); `leaked_containers=0` on all | pass |
| 1.2.d | Web client live-scripted e2e | fixture | TBD | macOS arm64 | Playwright Chromium 161, Vitest | `npx vitest run apps/web/src && npm run test:e2e` | Send, stream, disconnect/reconnect, reload, cancel, no duplicate messages (2x green) | Vitest 11/11 ok; Playwright 10/10 ok run 1 (8.8s) & run 2 (6.6s); `npm run build` ok (note: `test:unit` script needs `apps/web/src` filter) | pass |
| 1.2.e | First join (UI/API + guest isolation) | live | `7ea63ce` | macOS arm64 | Docker 29.1.3, SubQ `subq-savant-latest`, Playwright Chromium 161 | `python3 scratch/first_join.py` + `POLVO_LIVE=1 npx playwright test apps/web/e2e/live-subq.spec.ts` | Real file edit, disconnect/reconnect, restart+read, cancel, sentinel hash, guest cannot hit control API with credentials | **API join:** all 5 health prereqs `ok`; cross-space GET/SEND `404 thread_not_found`; turn 1 (`run_46fe941c`, `2537ms`, usage `4462/74`) wrote `HELLO-FIRST-JOIN-42` + SSE reconnect 1 `run.finished`/1 msg/1 tool; restart + turn 2 (`run_b2d68fd1`, `2023ms`, usage `4744/59`) read `HELLO-FIRST-JOIN-42`; cancel turn (`run_0df71ff6`, `3016ms`) -> `cancelled`; sentinel `af22d765fc36ba55` unchanged; `leaked_containers=0`. **Real Sandcrab guest (`run_00ed0341`, `16206ms`):** `curl host.docker.internal:4141` failed `EXIT=6` (Could not resolve host; template network `disabled`). Note: model ran first two segments; `<data_dir>` is unmounted. **Arbitrary local container (worst case):** bad `Host` -> `403`, spoofed `Host: 127.0.0.1:4141` no auth -> `401`. **UI live browser (`live-subq.spec.ts`):** 1/1 passed (`5.3s`): paired, sent prompt, aborted SSE once, reconnected, 1 assistant msg + tool visible, `HELLO-LIVE-UI-99` on host. | pass |
| 1.3.a | `backend_capabilities` & mounts | live | TBD | macOS arm64 | Docker 29.1.3 (libkrun TBD) | probe test | Staged RO tree, RW memory, 2 projects, non-nested mounts, device caps, symlinks | Not yet run | not run |
| 1.3.b | Guest-to-broker reachability | live | TBD | macOS arm64 | Docker 29.1.3 | probe test | Dummy upstream reachable via scoped mechanism, separate from UI API | Not yet run | not run |
| 1.3.c | qmd in guest image | live | TBD | macOS arm64 | Docker 29.1.3 | derived Dockerfile probe | Image delta, cold start, offline indexing measured | Not yet run | not run |
| 1.3.d | Git & worktree metadata in guest | live | TBD | macOS arm64 | Docker 29.1.3 | probe test | Git tooling, sandbox identity, worktree metadata visibility verified | Not yet run | not run |
| 1.3.e | Provider checks (SubQ/OpenRouter/OpenCode Go) | live | TBD | macOS arm64 | Sandcrab `d616b4c` | Rust probe | SubQ live, OpenRouter live, OpenCode Go status | Not yet run | not run |
| 1.3.f | ACP study (`polvo-bot`) | fixture | `f20aedb0` | macOS arm64 | read-only study | see `acp-study.md` | ACP lifecycle, mounts, antigravity profile, qmd notes documented | Completed read-only study in `docs/evidence/phase-1/acp-study.md` (`.git/HEAD` unreadable in sandbox; anchored to `f20aedb0`) | pass |
| 1.3.g | ChatGPT / Claude Code / Antigravity guest probes | blocked | TBD | macOS arm64 | vendor logins needed | guest launch & handshake | Handshake and shutdown inside guest | Pending user logins after ACP study | blocked |

## Remaining Gaps & Notes

- Never copy secrets, API keys, personal projects, or raw provider transcripts into this file.
