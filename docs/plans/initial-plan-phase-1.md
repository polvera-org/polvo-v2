# 1 · Prove the foundation

[Plan and decisions](initial-plan.md) · Next: [Spaces](initial-plan-phase-2.md)

**Goal:** retire the expensive unknowns before porting a whole app. One binary, local loopback first. Keep host paths and execution on the server so a later authenticated remote mode can reuse it. No LAN exposure yet. Confirm licensing before reuse. Use disposable projects and test accounts only.

## 1.1 Separate the new repository

- [ ] Verify Git root before initializing, staging or changing ignores. The inspected directory sits under a parent checkout. Keep work scoped to v2; obtain confirmation before creating a nested repo.
- [ ] Record source revisions, licenses, asset/font provenance and vendor redistribution constraints. Resolve reuse rights before copying. No dependency on an absolute developer path in a distributable build.
- [ ] Scaffold one Rust application with modules for HTTP, spaces, runtime and storage, plus `apps/web` and only necessary UI packages. Prefer Tokio/Axum, SQLite and React/Vite unless a spike disproves the fit. Node is build/dev tooling only.
- [ ] Pin a tested Sandcrab revision, lock Rust and frontend dependencies, document local overrides. Check the actual checkout against `docs/embedding.md`; do not assume a published version exposes `AgentBuilder`.

**Accept:** a fresh checkout builds without polvo-bot installed. One documented command runs the dev pair; a production build serves compiled web assets from Rust. Health identifies missing runtime prerequisites without exposing paths or credentials.

## 1.2 A vertical slice, not a mock server

- [ ] Start with Sandcrab's `examples/review_session.rs` pattern. Exercise a scripted model, a host caller tool and journal resume. Then replace the model with a real provider and tools with a sandbox spawner. Identify any missing public API before committing to an integration.
- [ ] Wire one React chat pane to create a run, receive ordered text/tool/terminal events and request cancellation. Persist a minimal event sequence with a unique request ID. Disconnect/reconnect during output.
- [ ] Select an explicit backend. Mount a temporary writing project and a separate read-only fixture. Confirm live host visibility, network mode, cleanup, startup latency and failure messages. Never fall back to executing commands on the host.
- [ ] Bind loopback only; enforce host/origin checks and per-install/session authentication for local APIs and streams. Keep browser credentials out of URLs. Verify arbitrary websites and sandbox processes cannot use the control API.

**Accept:** ask Crab to create a file and read it on a later turn. See one streamed answer and one file after reconnect. A write to the read-only fixture fails. Killing the backend yields an actionable error and no unsandboxed retry. Record a real run separately from CI fixtures.

## 1.3 Prove the boundaries early

- [ ] Prototype a staged agent folder, persistent memory, selected skills and two projects. Test non-nested mounts, device caps and symlinks on target platforms. Prefer one staged tree for immutable inputs over one mount per skill.
- [ ] Test guest-to-broker reachability using a dummy upstream and scoped handle, separately from UI reachability. Confirm actual network defaults; Crab templates may disable network. Document LAN exposure per backend.
- [ ] Check availability of ChatGPT login/refresh, OpenCode Go, OpenRouter, usage and cancellation from Rust. Complete the [polvo-bot ACP study](initial-plan-phase-7.md) before designing the vendor probes. Test launching both vendor ACP programs inside the intended guest architecture, handshake and shutdown. Record binary source, required login files, and any blocker; do not silently switch to a host CLI.
- [ ] Prototype qmd inside the actual guest image per the [wiki contract](initial-plan-wiki.md). Measure image delta, cold start and offline indexing. Verify Git tooling, sandbox Git identity for HTTPS remotes and guest-visible worktree metadata on each backend.
- [ ] Capture reference screenshots and interaction recordings of polvo-bot's roster, split chat, file view, settings, character states and narrow layout for phase 3.

**Exit gate:** record tested combinations and unresolved gaps. If embedding cannot provide a required capability, prefer a small upstream Rust change; decide explicitly before substituting a subprocess or building a parallel implementation. Stop if the sandbox or broker cannot enforce the boundary.
