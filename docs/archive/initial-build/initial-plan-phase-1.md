> Historical build record, not the runbook. For current docs see [docs/README.md](../../README.md).

# 1 · Prove the foundation

[Plan and decisions](initial-plan.md) · Next: [Spaces](initial-plan-phase-2.md)

**Goal:** retire the expensive unknowns before porting a whole app. One binary, local loopback first. Keep host paths and execution on the server so a later authenticated remote mode can reuse it. No LAN exposure yet. Confirm licensing before reuse. Use disposable projects and test accounts only.

## 1.1 Establish the build in this repository

- [x] `polvo-v2` is already an independent repository. Check `git rev-parse --show-toplevel` and `git status -sb`; do not reinitialize, reset, or modify sibling checkouts. Run `npm ci && npm run build` at the root and capture the [prototype baseline](implementation-handoff.md#first-dispatch).
- [x] Record revisions and check rights to retain/distribute existing code, character assets and fonts, including `apps/web/src/character/LICENSE`. Resolve replacement or licensing before shipping affected artifacts. Check vendor redistribution separately. *(Recorded in `docs/evidence/phase-1/rights.md`; root `LICENSE`, AGPL-3.0-only assets, and Anthropic/Google replies remain open owner decisions before shipping.)*
- [x] Add one Rust application (HTTP, spaces, runtime and storage modules) alongside the existing `apps/web`. Prefer Tokio/Axum and SQLite unless disproved. Serve the built assets from Rust; use Vite only for development with same-origin API forwarding. No production Node service or absolute developer paths.
- [x] Test a specific Sandcrab commit and lock the compatible `sandcrab-agent` and `sandcrab-sdk` sources together. Check in `Cargo.lock`; retain `package-lock.json`. Document clean dependency resolution and optional sibling overrides. `d616b4c` declares Rust 1.89 / edition 2024; its embedding guide warns against assuming published crates have `AgentBuilder`. Verify features with `cargo tree -e features`; avoid enabling `host-sandbox` in Polvo.

**Accept:** a fresh checkout builds without polvo-bot installed. One documented command runs the dev pair; a production build serves compiled web assets from Rust. Health identifies missing runtime prerequisites without exposing paths or credentials.

## 1.2 A vertical slice, not a mock server

- [x] Read Sandcrab `docs/{embedding,ownership,sessions,execution}.md`. From the tested Sandcrab checkout run `cargo run -p sandcrab-agent --example review_session` (`crates/sandcrab-agent/examples/review_session.rs`). Scripted model + `without_tools()` + in-memory store proves the caller loop, **not** guest execution, provider access or restart. Reproduce under v2’s pinned dependencies and prove disk resume across two processes separately.
- [x] Then use `AgentBuilder::sandbox` with an explicit `SandboxSpawner` and a live provider. Probe an actual guest tool call, not just session open: the executor is lazy. Record backend, OS/arch, SDK features, template and matching `crabd`, model route, first tool event and teardown result. Consult `docs/hosting.md` and `crates/sandcrab-agent/tests/{docker_e2e,libkrun_e2e}.rs` for host prerequisites.
- [x] Wire one React chat pane to create a run, receive ordered text/tool/terminal events and request cancellation. Persist a minimal event sequence with a unique request ID. Disconnect/reconnect during output.
- [x] Select an explicit backend. Mount a temporary writing project and a separate read-only fixture. Confirm live host visibility, network mode, cleanup, startup latency and failure messages. Never fall back to executing commands on the host.
- [x] Bind loopback only; enforce host/origin checks and per-install/session authentication for local APIs and streams. Keep browser credentials out of URLs. Verify arbitrary websites and sandbox processes cannot use the control API.

**Accept:** ask Crab to create a file and read it on a later turn. See one streamed answer and one file after reconnect. A write to the read-only fixture fails. Killing the backend yields an actionable error and no unsandboxed retry. Record a real run separately from CI fixtures.

## 1.3 Prove the boundaries early

- [x] Prototype a staged agent folder, persistent memory, selected skills and two projects. Check `Sandcrab::backend_capabilities` in `crates/sandcrab-sdk/src/lib.rs` before mounting. Live host sharing, block copies and guest sync have different write visibility and crash recovery. Do not count a copied directory as live. Test non-nested mounts, device caps and symlinks on target platforms. Prefer one staged tree for immutable inputs over one mount per skill.
- [x] Test guest-to-broker reachability using a dummy upstream and scoped handle, separately from UI reachability. Confirm actual network defaults; Crab templates may disable network. Document LAN exposure per backend.
- [x] Check availability of ChatGPT login/refresh, OpenCode Go, OpenRouter, usage and cancellation from Rust. Complete the [polvo-bot ACP study](initial-plan-phase-7.md) before designing the vendor probes. Test launching both vendor ACP programs inside the intended guest architecture, handshake and shutdown. Record binary source, required login files, and any blocker; do not silently switch to a host CLI. *(ACP study complete in `docs/evidence/phase-1/acp-study.md`; SubQ, OpenRouter, and OpenCode Go **live-passed**; **Claude Code ACP & Antigravity `agy 1.6.1` guest probes passed** in `probes/claude-acp.md` and `probes/agy-acp.md`; **ChatGPT `siwc` auth/stream live-confirmed from Rust** in `probes/chatgpt-siwc.md`, completion hit `subscription_sharing_usage_limit_exceeded` — see `gate.md` rows `1.3.e` and `1.3.g`.)*
- [x] Prototype qmd inside the actual guest image per the [wiki contract](initial-plan-wiki.md). Measure image delta, cold start and offline indexing. Verify Git tooling, sandbox Git identity for HTTPS remotes and guest-visible worktree metadata on each backend. *(Linked worktree `.git` absolute-path caveat recorded in `gate.md` row `1.3.d`.)*
- [x] Establish repeatable v2 browser fixtures for phase 3. Use `polvo-bot` only to research behavior not settled here. Document which checks can run without siblings, a guest or credentials.

**Exit gate:** record tested combinations and unresolved gaps. If embedding cannot provide a required capability, prefer a small upstream Rust change; decide explicitly before substituting a subprocess or building a parallel implementation. Stop if the sandbox or broker cannot enforce the boundary.
