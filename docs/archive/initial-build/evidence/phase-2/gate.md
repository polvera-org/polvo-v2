> Historical build record, not the runbook. For current docs see [docs/README.md](../../../../README.md).

# Phase 2 Gate Record

**Date:** 2026-12-19  
**Host:** macOS `arm64` (Apple Silicon), Node `v22.19.0`, Rust `1.100.1`, Git `2.x`  
**Base revision:** `4e0d6c5` (+ Phase 2C HTTP integration)

## Checks

| ID | Check | Kind | Command | Expected | Observed | Status |
|---|---|---|---|---|---|---|
| 2.1 | Offline bootstrap, main_agent protection/promotion/repair, move vs clone isolation | fixture | `cargo test -p polvo --test phase2_spaces --test phase2_http` | Offline bootstrap creates 1 Polvo + initial commit; non-empty dir untouched; main agent delete rejected (`409`); promotion atomic; missing ref repaired deterministically; clone gets new local `space_id` with zero inherited project bindings; move preserves local `space_id` | All 5 `phase2_spaces` + 2 `phase2_http` tests passed (`1.14s`) | pass |
| 2.2 | Root-confined files, revision conflicts, symlink escapes, external SOUL edits, invalid YAML diagnostics | fixture | `cargo test -p polvo --test phase2_spaces --test phase2_http` | External SOUL edit agrees across Settings (`GET /api/v1/spaces/{id}`) and Files (`GET /api/v1/spaces/{id}/file`); stale save returns `409 revision_conflict` with `current_revision` and `current_text` without clobbering; `..`/`.git`/symlink escapes rejected; invalid YAML reports file+field diagnostics without blocking browsing | Passed | pass |
| 2.3 | Attach ordinary folder, dirty Git repo, subfolder, detach | fixture | `cargo test -p polvo --test phase2_spaces` | Ordinary folder gets local Git history + prior version retrieval; dirty existing Git repo preserves unrelated user staging area when checkpointing app-owned file; subfolder does not create nested `.git`; detach keeps files/history | Passed | pass |
| 2.4 | Serialized checkpoints, empty commit avoidance, pause on merge conflict | fixture | `cargo test -p polvo --test phase2_spaces --test phase2_http` | Per-repo mutex serializes mutations; clean trees produce no empty commits; `MERGE_HEAD` pauses automatic checkpoints cleanly and surfaces `paused: true` in history | Passed | pass |
| 2.W | Shared wiki link graph, backlinks, ambiguity, code-block exclusion, space-isolated FTS5 search | fixture | `cargo test -p polvo --test phase2_wiki --test phase2_http` | Two spaces isolated; erasing index rebuilds cleanly from `wiki/*.md`; backlinks work without modifying target bytes; code blocks ignored; duplicate stems marked `ambiguous`; phrase-not-in-title search returns ranked snippet + heading anchor | Passed (2/2 `phase2_wiki` + HTTP wiki tests) | pass |
| 2.G | Full fixture gate | fixture | `./scripts/check.sh --skip-install` | All Rust, Vitest, Playwright checks pass with zero `polvo-bot`/`host-sandbox`/`sandcrab-guest` | Exit 0: 16 Rust tests, 11 Vitest, 12 Playwright passed (1 opt-in live skipped) | pass |

## Remaining / Deferred Notes

- Live `qmd` container search (`POLVO_WIKI_QMD=1` with `polvo-probe/qmd:test`) is wired with automatic fallback to per-space SQLite FTS5 when Docker/image is unavailable; offline FTS5 is verified in `phase2_wiki.rs`, and `qmd` container execution was proven in Phase 1 (`docs/evidence/phase-1/probes/qmd/README.md`).
- Remote Git push/sync via Space Git PAT is completed in Phase 4 (`4.4`).
