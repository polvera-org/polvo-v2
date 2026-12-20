> Historical build record, not the runbook. For current docs see [docs/README.md](../../../../README.md).

# Phase 1 / Phase 3 Browser & Unit Test Fixtures

Repeatable verification suites for the Polvo v2 web client and its backend integration, grounded in the current repo (`package.json`, `playwright.config.ts`, `scripts/check.sh`).

> **Sibling checkouts:** None of these suites require `../sandcrab` or `../polvo-bot`. `Cargo.toml` pins `sandcrab-agent` and `sandcrab-sdk` by git revision, and `scripts/check.sh` enforces that `polvo-bot`, `host-sandbox`, and `sandcrab-guest` remain absent.

## Fixture Matrix

| Suite | File(s) | Exact command | Build / runtime prereqs | Sibling checkouts (`../sandcrab` / `../polvo-bot`) | Docker / guest sandbox | Provider creds (`SUBQ_API_KEY`, etc.) | Coverage |
| --- | --- | --- | --- | --- | --- | --- | --- |
| **API unit tests** | [errors.test.ts](file:///Users/nicolas/workspace/code/polvera-org/polvo-v2/apps/web/src/api/errors.test.ts), [reducer.test.ts](file:///Users/nicolas/workspace/code/polvera-org/polvo-v2/apps/web/src/api/reducer.test.ts) | `npm run test:unit` | Node / `node_modules` | No | No | No | Pure v1 error envelope & code mapping (`retry`, `repair`, `run_id`, `PolvoApiError`/network errors); pure `liveThreadReducer` cursor deduplication, space filtering, `stream.reset` & cursor-gap resync with draft preservation, full streaming turn lifecycle, cross-thread cursor advance, credential-free SSE URL builder |
| **Prototype characterization (E2E)** | [prototype.spec.ts](file:///Users/nicolas/workspace/code/polvera-org/polvo-v2/apps/web/e2e/prototype.spec.ts) | `npx playwright test apps/web/e2e/prototype.spec.ts` | `npm run build` (`apps/web/dist`); serves static files on `127.0.0.1:0` with `/api/*` returning `404` | No | No | No | Desktop (`1440×900`) and mobile (`390×844`) Atlas Studio shell: agents/files sidebars, chat send + simulated delayed reply (`850ms` timer), single-click italic preview tab reuse & double-click keep, file tree expand/collapse + Markdown Preview/Raw/Edit controls, mobile drawers with no horizontal overflow |
| **Live scripted backend (E2E)** | [live-scripted.spec.ts](file:///Users/nicolas/workspace/code/polvera-org/polvo-v2/apps/web/e2e/live-scripted.spec.ts) | `npx playwright test apps/web/e2e/live-scripted.spec.ts` | `npm run build` and `cargo build -p polvo` (`target/debug/polvo`); spawns `serve --runtime scripted --scripted-delay-ms 220 --port 4199 --dev-space s1` in temp `--data-dir` | No | No | No | Serial `1440×900` live contract flow: UI pairing with one-time code, send + streamed scripted reply, mid-output SSE abort + `online` reconnect recovery with exactly one answer and preserved unsent draft, mid-run page reload with no duplicates, stop/cancel turn showing `cancelled` outcome with no duplicates |
| **Live SubQ + Docker vertical slice (E2E, opt-in)** | [live-subq.spec.ts](file:///Users/nicolas/workspace/code/polvera-org/polvo-v2/apps/web/e2e/live-subq.spec.ts) | `POLVO_LIVE=1 npx playwright test apps/web/e2e/live-subq.spec.ts` | `npm run build` and `cargo build --release -p polvo` (`target/release/polvo`); spawns `serve --runtime live --port 4198 --dev-space s1` with temp `--data-dir`, `--project`, `--readonly` | No | **Yes** (Docker / guest sandbox) | **Yes** (`SUBQ_API_KEY` in env) | Opt-in serial slice (`120s` timeout; skipped unless `POLVO_LIVE=1`): UI pairing, aborts first SSE stream to verify reconnect, prompts agent to write `HELLO-LIVE-UI-99` via bash tool to `/workspace/project/note.md`, asserts real host file contents, exactly one assistant message, no lingering thinking indicator, and visible `.pv-live-tool` |
| **Full Phase 1 fixture gate** | [check.sh](file:///Users/nicolas/workspace/code/polvera-org/polvo-v2/scripts/check.sh) | `scripts/check.sh` (or `scripts/check.sh --skip-install`) | Rust toolchain, Node/npm, Playwright browser | No | No (`live-subq.spec.ts` stays skipped unless `POLVO_LIVE=1`) | No | Verifies no `polvo-bot` refs, no `host-sandbox` feature, no `sandcrab-guest` crate; runs `npm ci` (unless `--skip-install`), `npm run build`, `cargo test -p polvo`, `npm run test:unit`, and `npm run test:e2e` |

## Playwright Configuration Notes

From [playwright.config.ts](file:///Users/nicolas/workspace/code/polvera-org/polvo-v2/playwright.config.ts):

- `testDir`: `./apps/web/e2e`
- `timeout`: `30_000` ms (`live-subq.spec.ts` overrides to `120_000` ms for the live turn)
- `fullyParallel`: `false`
- `retries`: `1` in CI, `0` locally; `trace: 'on-first-retry'`
- `baseURL`: `http://127.0.0.1:4141` (each spec starts its own server: ephemeral port for `prototype.spec.ts`, `4199` for `live-scripted.spec.ts`, `4198` for `live-subq.spec.ts`)

## Standalone Run Sequence (No Provider Key / No Docker)

```bash
npm run build
cargo build -p polvo
npm run test:unit
npm run test:e2e
```

`npm run test:e2e` executes `prototype.spec.ts` and `live-scripted.spec.ts`, and skips `live-subq.spec.ts` unless `POLVO_LIVE=1` is set.

## Phase 3 Follow-Ups

The current live browser fixtures exercise pairing, streaming chat, tool display, SSE reconnect, mid-run reload, and stop/cancel. The following surfaces still need live implementation and corresponding browser fixture coverage in Phase 3:

- **History** panel / version browsing backed by live workspace state
- **Backlinks** resolution across workspace markdown files
- **Proposal cards** (review/accept/reject actions)
- **Run controls** beyond the single `Stop run` / cancel path
- **First-use recovery** flows (missing provider key, unavailable sandbox, invalid/expired pairing code, origin/network error repair UX)
