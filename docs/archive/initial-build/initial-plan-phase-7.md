> Historical build record, not the runbook. For current docs see [docs/README.md](../../README.md).

# 7 · Claude Code and Antigravity via ACP

[Plan and decisions](initial-plan.md) · Previous: [Delegation](initial-plan-phase-6.md) · Next: [Overview](initial-plan-phase-8.md)

**Goal:** change the harness, not the workspace. Start from the phase 1 probes. Polvo's ACP client, lifecycle, adapters and event handling are Rust. Third-party programs and any required vendor runtime are sandbox payloads, never a second Polvo backend.

## 7.0 Required study before probes and implementation

Do this before the phase 1 ACP probes, then revisit the findings against the pinned versions before writing either Rust profile. Paths are relative to `../polvo-bot`. Study implementation, tests and failure reports, not just the public interfaces.

- [ ] Read `docs/plans/acp.design.md` and `acp.review.md` in that folder. Trace `packages/acp/src/{harness,connection,session,events,login,placed,computer,skills,errors}.ts` from launch through cancellation, resume and cleanup. Follow `packages/launcher-sandcrab/src/{spawn,mounts,recover}.ts` for guest placement and recovery constraints.
- [ ] Claude Code: trace `packages/plugins/claude/src/{acp-harness,acp,auth,args,files,harness,pin}.ts`. Distinguish ACP from legacy direct CLI paths. Study the pinned adapter/CLI pairing, `CLAUDE_CODE_EXECUTABLE`, initialization vs argv for MCP, new/load/resume options, model alias confirmation, login and skill staging. Reproduce relevant probes; do not inherit the old autonomy gate or CLI fallback.
- [ ] Antigravity: trace `packages/plugins/antigravity/src/{profile,login,recipe,pin,models,plugin}.ts`. Check guest HOME, Gemini directory, token refresh, session persistence, environment inheritance, long tool-call limits, compaction and usage reporting. Find the regression tests for each behavior in both plugins and shared ACP.
- [ ] Record a comparison table per vendor: source/test reference, legacy behavior, failure it prevented, keep/adapt/drop, pinned-version probe result and corresponding Rust regression test. Separate observed behavior from comments or inferred guarantees. Use sanitized fixtures only.

**Gate:** before probing, list the behaviors to verify. Before implementation, review actual probe results and identify remaining blockers. Before release, every retained workaround has a regression test or a documented live check. No legacy TypeScript backend dependency.

## 7.1 Common lifecycle

Sandcrab’s `crates/sandcrab-agent/src/acp/` implements a **server** for Crab, not the vendor client. For the phase 1 probes and production client, inspect `crates/sandcrab-sdk/src/{sandbox,process}.rs`: `Sandbox::spawn(ProcessSpec)` returns a `Process` and `OutputStream`. Verify separate stdio, successful initialization, a negotiated request, cancellation and process outcome; obtaining a handle alone proves none of these. Do not substitute `crab acp --host-sandbox`.

- [ ] Extract the smallest shared contract from phase 4: check readiness, start/load, submit a turn, stream events, cancel, close. Express capabilities for resume, models, tools and usage. Keep native Crab embedded; do not force it through ACP for symmetry.
- [ ] Implement ACP version negotiation and request correlation over guest stdio. Separate stderr diagnostics from protocol frames. Bound message sizes and timeouts, handle malformed output, EOF, late notifications and process exit. Check cancellation before escalating to sandbox teardown.
- [ ] Translate text, tool updates, usage and stop reasons into existing events. Never execute vendor filesystem/terminal requests against arbitrary host paths. Use guest operations only. Honor routine guest operations without asking; fail unsupported requests explicitly.
- [ ] Pass the same launch snapshot, skills, project bindings and identity as Crab. Expose Polvo spawn and proposal operations through a run-scoped bridge supported by the vendor, returning handles immediately. Verify native delegation cannot introduce an unmanaged second orchestration path.

**Accept:** run recorded event fixtures and an intentionally broken fake ACP process. No duplicate transcript on load, no dangling process on cancellation, no new UI protocol. Unsupported capabilities surface accurately before use.

## 7.2 Ship two verified profiles

- [ ] **Claude Code:** pin the tested CLI and compatible ACP adapter, guest runtime and checksums. Verify license/installation method. Test fresh login, resume, tools, model changes and noninteractive guest execution. Persist only demonstrated auth/session requirements; do not import the user's host configuration.
- [ ] **Antigravity:** validate `agy acp` against the selected release. Recheck `polvo-bot/packages/plugins/antigravity/src/profile.ts` observations: isolated HOME and Gemini directory, token refresh persistence, conversation state, inherited command environment and usage without cost. Do not assume old version behavior.
- [ ] For both, provide a Settings readiness check, connect/disconnect, installed version, clear update error and per-agent selection. Handle concurrent refresh safely. Explain guest-readable login risk. Removing a login stops its reuse; revoke proxy handles separately. If redistribution is unavailable, document an approved installation flow before promising bundled support.
- [ ] Scope native conversation IDs by account, harness, space and thread. Before changing harness or incompatible session mode (including Crab → ChatGPT Subscription), name both routes, require confirmation and warn that **all affected conversations will continue from a summary and may lose context**. Scope this to one thread for chat overrides and to all inheriting agents for a space default. Cancel changes nothing. Same-harness model changes with compatible state need no warning.
- [ ] Preserve visible threads, drafts, history and running attempts. On each thread’s first subsequent turn create a compatible native session, send a handoff summary and try to include the full eligible transcript, compacting to fit. Preserve decisions, pending work, tool results and artifact references; never transfer secrets, native tokens or hidden reasoning. Persist the handoff per thread and revision to avoid replay on retry or restart. Test long histories, failures and switching back.

**Exit gate:** for each real harness, sign in, start a chat, write an assigned file, use a skill, update memory, propose a SOUL change, interrupt, resume if supported, retrieve a wiki note, run as a child and test Polvo dispatch using that harness. Verify missing binary, expired login, wrong architecture and unavailable model. Run a mixed-harness graph; compare UI and usage with native evidence. Missing required parity is a release decision, not a silent fallback to Crab.
