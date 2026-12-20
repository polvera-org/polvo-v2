> Historical build record, not the runbook. For current docs see [docs/README.md](../../README.md).

# Polvo v2 · Initial plan

**Implementation starts here.** Read the [orchestrator handoff](implementation-handoff.md) before splitting work. The [brief](../../../BRIEF.md) explains intent; the confirmed decisions here and specific phase contracts incorporate later decisions. `apps/web` is the working UX baseline, **not** evidence of production integration. Check off phase tasks only with the evidence in their acceptance gates. Technical defaults are proposals unless explicitly confirmed.

## The experience we are building

Connect one model account and meet Polvo, the only agent in a new space. Add an ordinary folder without learning Git. Ask Polvo to investigate a bug, fix it and update the docs. It asks clarifying questions, confirms the plan in chat, creates the specialists it needs and dispatches them. Watch investigation, parallel implementation and documentation, then verification and integration. Open any child conversation beside a changed file. Close the browser; work continues. Return to the same arrangement. The lead remembers a convention immediately, but when it wants to change its standing instructions, you see a diff right in the conversation. Overview shows what the work consumed.

The design test: **Can I ignore the machinery while work is going well, and see exactly what happened when it isn't?** No sandbox dashboard, task approval inbox, mandatory flow designer or setup wizard for every agent.

## Fixed scope

- All product backend code in Rust on Sandcrab. Built-in Crab; Claude Code and Antigravity via ACP. Evolve the existing React app. `polvo-bot` is a read-only behavioral reference, never a build dependency or a source tree to transplant. No legacy backend or Node service.
- Only **Overview · Workspace · Settings** in the strip. Workspace is home. Agents on the left, multiplexed chats and files in the middle, files on the right. Keep the space switcher separate from destinations.
- Every space is a local Git repo with agents, skills, wiki and projects. User edits are direct. Agent identity/config changes are proposals; memory writes are direct. Spawn only, no agent-as-a-tool. A lead coordinates dependency graphs.
- Trust agents within their environment. Sandboxing and credential proxying, not per-command approvals. No automations, review queue, live quota integration or placeholders for removed destinations. Only quota may use demo data in production. No port of the plugin marketplace, voice, team administration or old permission system.

## Execution map

| Phase | What must work at the exit | Requires |
|---|---|---|
| [1 · Prove the foundation](initial-plan-phase-1.md) | A React pane talks to Rust and a real isolated Crab turn edits a fixture | Confirm rights for existing assets; verify SDK revision |
| [2 · Spaces and files](initial-plan-phase-2.md) | Create, reopen, edit and relocate a Git space without a second config database | 1 |
| [3 · Workspace and Settings](initial-plan-phase-3.md) | Navigate real spaces, arrange panes, edit files and configure agents | 1 for UI work, 2 for integration |
| [4 · Daily-use Crab](initial-plan-phase-4.md) | Start, interrupt and resume real work with configured skills, credentials and memory | 2–3 |
| [5 · Self-improvement](initial-plan-phase-5.md) | Approve, reject or steer a proposed change in its original chat | 4 |
| [6 · Spawn and orchestration](initial-plan-phase-6.md) | Observe parallel children, recover failures and deliver a verified result | 4–5 |
| [7 · Vendor harnesses](initial-plan-phase-7.md) | Run the same workspace through two real ACP adapters | 4 for adapter work, 5–6 for parity |
| [8 · Overview and release](initial-plan-phase-8.md) | Reconcile real activity and usage, demonstrate the full journey on a clean machine | Usage starts in 4; final gate needs 1–7 |

**First dogfood milestone:** end of 4. Use Polvo to build its remaining phases. **Initial release:** end of 8. Do not wait until 8 to capture usage or until 7 to investigate vendor feasibility. Each phase ends with tests, a human demo and a note of unverified platform/provider combinations; a scripted fixture is not a live pass.

## Confirmed product decisions

1. **Distribution:** one Rust binary serves the React app locally first. Self-hosted remote access later using the same binary, not a second backend. No remote listener in the initial local release.
2. **Projects:** attach existing repositories or ordinary folders. Version both internally. Git is optional knowledge; show branch, commits and sync details in collapsed panels.
3. **Portability:** automatically commit space changes. Track agents, memory, skills, wiki and logical project references. Chats, usage, proposals, secrets, layouts, indexes and absolute paths stay local. Local commits never require a GitHub account.
4. **Git autonomy:** agents work in the live folders, also when several work at the same time. An agent that needs a separate worktree creates it. Agents commit, integrate, push and merge autonomously, including to main; Polvo commits its own changes to the space and never merges or pushes. The owner scopes a space PAT; its effective provider permissions, not a second Polvo policy, govern accessible repositories and actions. Git uses a sandbox identity configured under Space, separate from the proxy for agent-assigned services.
5. **Main agent:** every space has exactly one. Polvo is the sole starter and initial main agent. The user can promote another agent; the main agent cannot be deleted. Orchestration and built-in workspace operations follow the role, not the name. Throughout this plan “Polvo” as coordinator means the current main agent.
6. **Delegation:** centralized dispatch first. Model arbitrary configured delegation edges from the outset; enable bounded nesting later. Candidate limit: two hops below Polvo.
7. **Planning:** by default Polvo asks questions and confirms the initial plan in conversation. This is editable guidance, not an execution gate. The user can override it or accept Polvo’s proposal to remove it. After dispatch Polvo autonomously revises the live DAG, recovers, verifies and integrates. Deliver a single Git-tracked `.plan` attachment: Markdown with one `polvo:flow` YAML fence, not a checklist or two sibling files. **View plan** opens the document beside chat when possible. See [workspace behavior](initial-plan-phase-3.md) and [plan format and scheduling](initial-plan-phase-6.md#62-spawn-only).
8. **Trust:** unrestricted shell, installs and internet within the sandbox. Assigned projects and shared wiki writable, assigned skills mounted read-only, other identities absent. Agents may author new skills for themselves through a scoped operation; sharing requires explicit assignment. Memory direct; core changes proposed. Service credentials proxied, native harness login exceptions explicit.
9. **Knowledge:** shared, linked Markdown wiki with backlinks, automatic discovery and maintenance, sandbox-bundled qmd retrieval, full-text search at minimum and semantic search where feasible. Personal memory remains distinct. See [knowledge contract](initial-plan-wiki.md).
10. **Overview:** selected space only. Real tokens, active agents, reported API charges plus monthly subscription fees. No API-equivalent estimates. Only quota is mocked. Global reporting is deferred.

## Remaining decisions and working defaults

- **Licensing:** `polvo-bot/apps/web/package.json` declares AGPL-3.0-only. The prototype already contains adapted assets and character code (see [provenance](../../../README.md)). Confirm v2 licensing, retention/replacement and distribution rights; separately verify vendor redistribution.
- **Sync cadence:** automatic local commits are settled. Proposed: agent-directed pushes and explicit sync, not automatic publication of every checkpoint.
- **Subscription attribution:** use the prototype’s single billing space per account as the working default. Confirm before release whether to support splitting a fee.
- **New agents:** proposed autonomous creation using inherited defaults within Polvo’s available grants; changes to an existing identity remain proposals. Confirm whether created specialists persist by default.

## Architecture and ownership

| Owner | Owns | Must not become |
|---|---|---|
| React | View state, pane layout, character animation, optimistic drafts | A scheduler or source of agent truth |
| One Rust service | Space registry, file operations, sessions, proposals, spawn graph, usage, credential broker, HTTP and event stream | A generic workflow platform or second sandbox engine |
| Git working directory | Human-editable durable space definition | Secret store or database of live work |
| Local SQLite outside Git (proposed) | Thread index, run events, pending decisions, graph state, usage and local bindings | A competing copy of agent configuration |
| Sandcrab and harnesses | Sandbox lifecycle, native journals, model calls, tool execution | A second independent delegation authority |

A **space** contains agent definitions. A **thread** is one conversation with one agent. A **run** is one execution of work in a thread. An explicit retry creates a new run, never reopens the previous one. A **plan** belongs to a lead thread; each ready node spawns a child thread, with retry attempts recorded separately. A **pane** is a view, not an owner of work. Switching spaces or closing a tab never cancels a run. Configuration is snapshotted at launch; changes apply at the next launch, except credential revocation which must take effect immediately at the proxy.

Proposed transport: same-origin JSON commands/queries and a resumable server event stream. Use stable space, agent, thread, run and event IDs, a per-space cursor, and a client request ID for mutating retries. Persist important transitions before broadcasting. Refresh from a snapshot on a cursor gap. Keep native journals authoritative for model context; never feed UI replay back as a new prompt. No background task starts solely because the browser reconnected.

## Evidence from sibling checkouts

Paths below are relative to the named sibling; revisions are inspection anchors, not dependency pins.

- `sandcrab` at `d616b4c`: start with `docs/{embedding,ownership,sessions,execution}.md`. [Phase 1](initial-plan-phase-1.md) identifies concrete Rust probes. CLI behavior and support for a backend in isolation do not establish compatibility with this application.
- `polvo-bot` at `f20aedb0` (v0.5.5; earlier inspection `a78809d5`): `apps/web/src/layout/Shell.tsx` couples the frame to calls and presence; `layout/panes/tree.ts` is pure but imports shared schemas. `packages/character/src/index.ts` exposes the rendering engine independently. `packages/launcher-sandcrab/src/mounts.ts` and `packages/plugins/antigravity/src/profile.ts` document mount and login constraints. Use backend code as behavioral evidence, not a porting checklist.

## Change rule

When adding anything, name the user action it enables, its one source of truth and the test that proves it. If a feature needs a fourth destination, a new permission dialog or another long-lived service, reopen scope here first.
