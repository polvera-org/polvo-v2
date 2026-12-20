> Historical build record, not the runbook. For current docs see [docs/README.md](../../README.md).

# 4 · Daily-use Crab

[Plan and decisions](initial-plan.md) · Previous: [Web](initial-plan-phase-3.md) · Next: [Proposals](initial-plan-phase-5.md)

**Goal:** real work, one setup, no routine approvals. This is the first dogfood gate.

## 4.1 Connect a model once

- [ ] Use the tested Rust integration from phase 1. Compose `AgentBuilder` with model client, session store, sandbox spawner, skill source and Polvo caller tools. Review `crates/sandcrab-agent/src/llm/{provider,siwc,opencode_go}.rs` at the pin. Presets for SubQ and OpenRouter are not evidence of working authentication or multi-account isolation. Check default built-ins; disable competing delegation and any execution path outside the sandbox. Avoid a nested sandbox or second model loop.
- [ ] Credentials → AI Providers offers ChatGPT, Claude and Google (Antigravity) sign-in, with native harnesses implemented in [phase 7](initial-plan-phase-7.md). The API-key allowlist is OpenCode Go, SubQ, OpenRouter, OpenAI and Anthropic. Support multiple named accounts per provider, reusable across spaces on this installation. Keep secrets in encrypted local storage; use stable account bindings, not names. Disconnect invalidates affected routes across spaces and must not silently select an alternative. Verify SubQ compatibility before advertising live support. Reuse Sandcrab's provider clients and login mechanisms where public. Verify refresh, cancellation, expired login, provider/model compatibility and actionable reauthentication in the browser.
- [x] Keep account material in host-protected storage outside spaces. Persist opaque account references and model defaults. Agents inherit a space default unless overridden. Never send stored key values back to React. Avoid raw request bodies in logs.

**Accept:** live smoke one turn per promised provider, identify the served model or mark it unknown, restart and reconnect. Invalid credentials do not trigger a silent provider change. An agent created with defaults can chat without another setup screen.

## 4.2 Build the working environment

- [ ] Resolve one immutable launch snapshot per attempt. Start a Sandcrab environment on demand, reuse during the active session where supported, release on idle/end and restore from durable state. Browser lifetime is unrelated. Set explicit backend/network mode; fail clearly if any required mount is impossible.
- [ ] Choose **one** execution path. At `d616b4c`, `SandboxSpawner::spawn` receives no session parameters. With `.sandbox(spawner)`, capture the authorized mount set per launch and stage assigned files yourself. If using `.skill_stager()`, the builder instead requires `.executor_factory(...)`; consume `ExecutorOptions.skill_mount` read-only and prove the factory still runs tools inside Sandcrab. See `src/builder{,/session}.rs` and `src/engine/exec.rs` in `sandcrab-agent`. Test concurrent sessions with disjoint skills.
- [ ] Expose only assigned projects read/write, configured skills read-only, shared wiki read/write with [qmd discovery and maintenance](initial-plan-wiki.md), the agent's own staged files and scratch. Use a staged copy for identity, not a writable bind of `agents/` or the space’s `.git`. Never mount the entire space, host home, runtime database or other agents' folders.
- [ ] Compose Polvo’s built-in workspace operations independently from user-editable personality and planning guidance. Verify a renamed Polvo with an empty SOUL still understands space navigation, memory, specialist creation and dispatch as those capabilities land. Enable sandbox internet explicitly.
- [x] Allow an agent to create and self-assign a new `SKILL.md` through a scoped operation. Validate paths and metadata, reject overwrites and links outside the skill, and leave existing skills mounted read-only. No implicit grants, new credentials or sharing with other agents. Verify a sibling cannot use the new skill until assigned explicitly.
- [ ] Load SOUL, a concise capability summary, MEMORY index and skill descriptions once. Fetch linked notes, full skill bodies and wiki pages on demand. Bound context, resolve links within roots and detect duplicate project instructions Sandcrab already injects. Show a compact context summary in the thread.
- [x] Polvo owns file persistence, not Sandcrab’s `MemoryProvider` port. Implement the memory write route now: update `MEMORY.md` and `memory/` without approval, safely persist before teardown and handle conflicts per phase 5. Until proposals ship, non-memory edits report that they cannot be applied, never fake success.
- [ ] Permit ordinary reads, edits, shell commands, package installs and network use without prompts inside granted boundaries. Document what persists and warn that changes to a directly attached project are real. No separate tool permission matrix.

**Accept:** an assigned project edit appears in the editor; an unassigned sentinel is absent. Skills and notes load on demand. New scratch disappears on fresh launch; durable files remain. A failed mount never broadens the sandbox. Cancel and restart leave no orphaned work.

## 4.3 Broker user credentials

- [x] Separate model account auth from agent-usable service credentials. Register a named credential with its upstream and injection scheme. Agent YAML lists aliases only. Resolve aliases against encrypted space-local bindings and mint a short-lived handle tied to the run and upstream. Explicit assignment is required even for Polvo. Support bearer, API key header and basic auth with an exact HTTPS origin. No native service secrets in guest environment variables or prompts.
- [x] Keep the broker separate from control endpoints. Inject the actual secret only at the intended upstream; reject arbitrary targets, credential-forwarding redirects and expired handles. Revoke on removal, cancellation and teardown. Do not claim the proxy filters unrelated internet traffic.
- [ ] Keep provider-native guest logins exceptional and explicit in Settings. A guest may read such a login; do not describe it as proxy-protected. Document that assigned services can be used without asking and project files may themselves contain credentials.

**Accept:** a local dummy upstream receives the right credential; a different upstream, a sibling agent and a revoked run cannot use it. Canary values are absent from guest env, Git, logs, UI and event storage for proxied credentials. No per-request approval UI.

## 4.4 Space Git integration

- [x] Git is configured in Space, not in the service credential picker. Make one optional space Git identity available inside the sandbox, independent of explicit per-agent service grants. Explain that the owner limits authority at the provider. No extra repo allowlist, protected-branch policy, approval or read-only proxy imposed by Polvo. Provider protections still apply.
- [ ] Support guest Git HTTPS operations and provider API calls, including list, clone, fetch, push and merge. Use an isolated sandbox Git credential helper, not a PAT embedded in a URL, env, tracked config, history or logs. Treat this identity as usable by guest code, not proxy-protected. Keep upstream identity fixed; no forwarding secrets on redirects. Local commits and merges also work offline without a PAT.
- [ ] Exercise a disposable remote: discover an unattached repository, clone inside the guest, push a branch and merge to main without prompting. Repeat with a restricted PAT and protected branch: surface the provider refusal, preserve local commits and never silently change accounts. Disconnect clears the guest binding and cached helpers immediately; document provider-side revocation for any token already exposed.

**Accept:** a project mount limits local filesystem access, not provider authority. A token valid in one space is unavailable in another. Plain folder history works with no provider connected.

## 4.5 Own the run lifecycle and evidence

- [x] Define `queued → starting → running → succeeded | failed | cancelled | interrupted`. Add `waiting_for_children` in phase 6. A terminal run cannot reopen. One active attempt per thread. User stop requests cancellation and waits for actual teardown; repeated stop is harmless.
- [ ] Rust owns `EngineHandle` and drains events without a browser. On `ToolCallWaiting`, validate the scoped operation, deduplicate side effects and `submit_tool_result` for that call ID, including errors. Never expose arbitrary host execution. `Retry` invalidates provisional deltas; `Error` can mean unsaved journal rather than turn failure. Surface durability loss. Derive turn outcome from `TurnFinished`, not EOF.
- [ ] `cancel()` stops a turn, not necessarily its sandbox. On stop, eviction or shutdown explicitly `close()`, drain to `Closed`, inspect `destroy_error` and reconcile failed cleanup. Set an idle policy. Do not reopen a locked journal. Dropping the last handle closes the session, so a browser subscription must never own it.
- [ ] Start with `SessionOptions::new().scope(stable_scope)`. Before `.resume`, verify the exact journal’s ownership, current membership, grants, account and route; rebuild bindings and set the same scope plus `.authorize_resume(&id)` only after authorization. Native compatibility checks do not prove account identity. Resume restores context, not a live guest.
- [ ] Stream ordered text, tool start/result, usage, errors and terminal events. Store bounded display output, not unbounded stdout. Scope native session IDs to space, thread, harness and account. Resume only with current grants; if stored mounts or identity are incompatible, start a visibly linked fresh session instead.
- [x] Write a usage record per model response with stable dedupe key, timestamp, space/agent/thread/run, provider, account alias, served model, normalized token categories and cost provenance. Distinguish deltas from cumulative totals. For Crab ingest `EventKind::Usage` once per response, not also `TurnFinished.usage`. Preserve `usage.cost_nanousd` as optional integer reported cost; `cost::cost` may substitute a price estimate. Preserve partial usage on failure. See [Overview](initial-plan-phase-8.md).
- [x] On service boot reconcile active attempts; reconnect only when proven live, otherwise mark interrupted and offer explicit retry. Never blindly replay a turn that may have edited a file. Rebuild UI from snapshot plus cursor.

**Exit gate:** dogfood a real project change with a skill. Close the browser mid-run, reconnect, stop a long command, reopen after process restart and continue a thread. Check one usage entry per response, one terminal event per attempt and no duplicate edits after reconnect. Test provider timeout, revoked binding and disk-write failure.
