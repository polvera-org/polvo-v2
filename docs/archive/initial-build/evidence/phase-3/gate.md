> Historical build record, not the runbook. For current docs see [docs/README.md](../../../../README.md).

# Phase 3 Gate Record

**Date:** 2026-12-19  
**Host:** macOS `arm64` (Apple Silicon), Node `v22.19.0`, Rust `1.100.1`, Playwright Chromium `161`, Vitest `5.1.2`  
**Base revision:** `06664e8` (+ Phase 3 web & E2E integration)

## Checks

| ID | Check | Kind | Command | Expected | Observed | Status |
|---|---|---|---|---|---|---|
| 3.1.a | Pure Workspace tree & preview tab invariants | fixture | `npm run test:unit` | Distinct IDs, split/collapse, single replaceable preview slot vs keep, resize clamp | `workspaceTree.test.ts` + `errors.test.ts` + `reducer.test.ts`: 14/14 passed (`124ms`) | pass |
| 3.1.b | Desktop (1440×900) & Mobile (390×844) characterization | fixture | `npx playwright test apps/web/e2e/phase3-characterization.spec.ts` | Exactly 3 destinations (`Overview`, `Workspace`, `Settings`), 5 Settings sections, Light/Dark theme switch, zero horizontal overflow on mobile | 2/2 passed (`741ms` desktop, `114ms` mobile) | pass |
| 3.2 | Live Workspace History, Wiki Search, Backlinks, Settings↔Files agreement & 409 conflict preservation | fixture | `npx playwright test apps/web/e2e/phase3-workspace.spec.ts` | Pairs with real Rust server, creates Git space, verifies external `SOUL.md` edit agrees across Settings & Files API, stale save returns `409 revision_conflict`, collapsed History panel displays real Git commit (`Initial space bootstrap`), Wiki Search finds phrase not in title (`PhraseMarker7731`), exactly 3 destinations | 1/1 passed against real `target/debug/polvo` | pass |
| 3.G | Full fixture gate | fixture | `./scripts/check.sh --skip-install` | Build + Rust + Vitest + Playwright all green | Exit 0: 16 Rust, 14 Vitest, 13 Playwright passed (1 opt-in live skipped) | pass |

## Notes

- Plain `npm run dev` (when no backend is detected on `/api/v1/health`) continues to run the Atlas Studio prototype cleanly.
- Connected mode (`polvo serve` / `npm run dev:all`) surfaces live Git space History, live Wiki FTS5 search, live Wiki Backlinks/Outgoing/Unresolved connections, conflict-safe revision handling, and first-use recovery hints.
