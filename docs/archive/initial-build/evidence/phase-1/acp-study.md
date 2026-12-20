> Historical build record, not the runbook. For current docs see [docs/README.md](../../../../README.md).

# Phase 1 — `polvo-bot` ACP Study & Boundary Documentation

> **Status:** Read-only source study complete (no code changes, no live probes run).
> **Base workspace:** `/Users/nicolas/workspace/code/polvera-org/polvo-v2`
> **Reference repo:** `/Users/nicolas/workspace/code/polvera-org/polvo-bot` (anchored at `f20aedb0` per `docs/plans/initial-plan.md`; `.git/HEAD` unreadable inside read-only research sandbox)

---

## 1. Study Scope & Unreadable Paths

Files read directly (all under `../polvo-bot/`):
- Plans/reviews: `docs/plans/acp.design.md` (§0–§13), `docs/plans/acp.review.md` (Round 1 & Round 2).
- Shared ACP (`packages/acp/src/`): `harness.ts`, `connection.ts`, `session.ts`, `events.ts`, `login.ts`, `placed.ts`, `computer.ts`, `skills.ts`, `errors.ts`, `bridge.ts`, `local.ts`.
- Sandcrab launcher (`packages/launcher-sandcrab/src/`): `mounts.ts`, `spawn.ts`, `recover.ts`, `map.ts`.
- Claude Code (`packages/plugins/claude/src/`): `acp-harness.ts`, `acp.ts`, `auth.ts`, `args.ts`, `files.ts`, `harness.ts`, `pin.ts`.
- Antigravity (`packages/plugins/antigravity/src/`): `profile.ts`, `login.ts`, `recipe.ts`, `pin.ts`, `models.ts`, `plugin.ts`.
- Regression tests read (first 120 lines each):
  - `packages/acp/test/{session,bridge,local}.test.ts`
  - `packages/plugins/antigravity/test/profile.test.ts`
  - `packages/plugins/claude/test/{acp,args}.test.ts`
- Polvo v2 plans read: `docs/plans/initial-plan-phase-7.md`, `docs/plans/initial-plan-wiki.md`.

**Unreadable / not read in this pass:**
- `../polvo-bot/.git/HEAD` (sandbox `Operation not permitted`).
- Directory listings of `../polvo-bot/packages/{acp,launcher-sandcrab,plugins/antigravity,plugins/claude}/test/`.
- `docs/research/acp-spike*.md`, `packages/acp/src/{probe,read-only}.ts`, `packages/plugins/claude/src/{plugin,settings,models,acp-lock}.ts`.

---

## 2. Shared ACP Lifecycle Trace (`packages/acp/src/*`)

### 2.1 Transport & Connection (`connection.ts`, `docs/plans/acp.design.md` §1)
- One process per run; one `session/prompt` per process. Next turn spawns a new process and resumes by session ID (`acp.design.md:34-35`, `session.ts:1-3`).
- `openConnection(transport, handlers)` (`connection.ts:85-136`):
  - **Pre-parse interception:** `session/update` notifications (no `id`) are pulled off the stream *before* `@agentclientprotocol/sdk` validates them (`connection.ts:73-76`). This avoids SDK schema drops on vendor extensions (Antigravity sends extra fields, snake_case duplicates, unknown update kinds, string JSON-RPC IDs).
  - **Non-JSON lines:** Silently dropped and counted (`connection.ts:69-71`). **Never logged**, because a line can contain the MCP bearer token (`connection.ts:7-8`). If `dropped() > 0`, a single non-fatal `error` event is emitted at `finish()` (`session.ts:445-447`).
  - **Server-to-client requests:** Only `session/request_permission` is accepted; any other method (including vendor fs/terminal requests) returns `RequestError.methodNotFound` (`connection.ts:95-98`).
  - **Timeouts:** `SETUP_TIMEOUT_MS = 60_000` for pre-prompt RPCs; `MODE_REPORT_MS = 5_000` waiting for mode confirmation (`session.ts:31-33`). `session/prompt` itself has no timeout in `connection.ts` (raced against `ctx.stop`).

### 2.2 Session Lifecycle (`session.ts:482-539`)
1. **`initialize`** (`session.ts:271-292`): Sends `protocolVersion: 1`, `clientCapabilities: { fs: { readTextFile: false, writeTextFile: false }, terminal: false, session: { compaction: {} } }`, `clientInfo: { name: "polvo", version: "1" }`. Version mismatch is fatal with `retry: false`. Reads `agentCapabilities.sessionCapabilities.resume` (or snake_case) and `loadSession` (or `load_session`).
2. **`openSession`** (`session.ts:344-373`):
   - `start` → `session/new` with `{ cwd, additionalDirectories?, mcpServers, _meta?, systemPrompt? }`.
   - `resume` → prefers `session/resume`; falls back to `session/load` if `resume` is not advertised (`session.ts:360`). During `session/load`, `ctx.replaying = true` drops all replayed `session/update` notifications (`session.ts:218,363-365`) to prevent duplicate transcripts.
   - `mcpServers` is empty for auxiliary/summary runs (`session.ts:304`).
   - `persona: "std"` puts `req.instructions` (+ optional skills index) in `systemPrompt: { mode: "append", content: [{ type: "text", text }] }` on new/resume/load alike (byte-identical for prompt cache stability, `session.ts:336-342`).
   - Emits `{ kind: "conversation", id }` before hardening (`session.ts:525`).
3. **`harden`** (`session.ts:411-439`, **fail-closed**):
   - Always runs on both `start` and `resume`.
   - Checks `offeredModes` includes `wanted` (`modes.edit` when `permission === "edit"` and not auxiliary, else `modes.read`).
   - Calls `session/set_mode`. If `profile.modeReport === "changes"` and `ctx.current === wanted`, skips waiting for a notification (Antigravity returns `{}` without emitting an update when already in `default`).
   - Verifies resulting mode equals `wanted` and is not in `profile.forbiddenModes`. Any mismatch, timeout, or error emits fatal `retry: false` and kills the transport (`session.ts:377-379`).
   - Sets `model` (via `modelValueFor`, falling back to raw model ID if offered list has raw ID instead of alias) and `profile.modelOptions(req.model)` via `session/set_config_option`, verifying echoed `currentValue` matches (or `profile.sameModel(echoed, value)` returns true).
   - Re-checks `ctx.current === wanted` after option changes (`session.ts:436`).
   - Sets `ctx.hardened = true`. Any later `current_mode_update` naming another mode or forbidden mode kills the run fatally (`session.ts:249-250`).
4. **`prompt`** (`session.ts:451-479`):
   - Sends `session/prompt` with `[{ type: "text", text: promptText(...) }]`. For `purpose === "compact"`, sends bare `req.prompt` without context framing (`session.ts:85`).
   - Raced against `ctx.stop`.
   - Stop reasons: `end_turn` and `cancelled` (agent-initiated, e.g., after refusal) map to `ok: true`; others map to `ok: false`. Empty text after a refusal emits `"Stopped: <deniedLast>"` (`session.ts:475-477`).
   - Before emitting `result`, flushes pending compaction, emits prompt `usage` (`mode: "total"`), calls `closeOpenTools()`, and emits a non-fatal error if any non-JSON lines were dropped.
5. **Cancel** (`session.ts:531-537`, `acp.design.md:87-88`):
   - `onCancel()` sets `cancelled = true`, sends best-effort `session/cancel` notification, and triggers `ctx.stopNow()`.
   - Kernel then kills the process group immediately (`proc.cancel(grace)`). No `result` event is emitted.
6. **Cleanup / Exit**: `conn.close()` runs in `finally` (`session.ts:528`). Kernel calls `transport.end()`, waits `settleMs` (default 2000ms), then kills the process group (`acp.design.md:89-90`).

### 2.3 Events & Usage (`events.ts`)
- Lenient parsing via `pick(o, camelKey, snakeKey)` (`events.ts:87-93`).
- `agent_message_chunk` → `{ kind: "text", delta: true }`, filtered by `profile.noise`. Resets `state.text` after each tool call (`events.ts:258-259`).
- `tool_call` / `tool_call_update` → merges fields into `ToolCallView`, emits `turn { n }` (one per new tool call — **not** per model turn) + `tool { phase: "start"|"update"|"end" }`.
- `usage_update` → `context { usedTokens, limitTokens }`, optional `requestUsage` (`mode: "delta"`), optional `cost` (`mode: "total", estimated: false`).
- `compaction_update` → only handled when `profile.capabilities.compaction === "self"` (`events.ts:441`).
- `outputOf` (`events.ts:339-357`) extracts text from `content` or `rawOutput`; **no exit code** is present in recorded Claude/Codex/Antigravity frames.
- On `unaskedWrites` watch kill (`session.ts:234-244`), closes open tools via `failTool` + `closeOpenTools` before emitting fatal `retry: false` and killing the transport.

### 2.4 Error Mapping & Secret Scrubbing (`session.ts:95-215`, `errors.ts`)
- `AcpError` codes: `refused_run`, `hardening_failed`, `bad_path` (`errors.ts:4-10`).
- JSON-RPC `-32000` or `/auth(entication|orization)? required/i` → fatal `retry: false` with `profile.auth.notSignedIn` (`session.ts:179-188`).
- `scrubToken` strips `req.mcp.token` from error messages/data/stderr before redacting and clipping to `MAX_CAUSE_CHARS = 200` (`session.ts:113-153`).

### 2.5 Host Placement, Links, Skills & Control-File Stripping (`local.ts`, `skills.ts`, `computer.ts`, `placed.ts`, `login.ts`)
- `local.ts` is the only file in `@polvo/acp` touching `node:fs` and the launcher.
- **Secure folder creation (`local.ts:149-230`):** Folders created one level at a time with `0o700`, opened via `O_RDONLY | O_DIRECTORY | O_NOFOLLOW`, then `fchown`/`fchmod` through the fd.
- **Per-run links (`local.ts:248-259`):** Every link path must be strictly inside a `perRun` dir; its target must be inside `req.stateDir` (or developer's `HOME` when `!req.runAs && auth.kind === "login"`).
- **Control-file stripping (`local.ts:359-466`):** Climbs up to `MAX_CLIMB = 64` parents from `workdir` and `extraDirs` stopping at `.git`. Deletes listed paths via the run user without following symlinks. Note from Review L6: stopping at `dataDir` was not yet implemented.
- **Skills (`skills.ts:1-181`):** Content-addressed under `<stateDir>/<id>/skills/<sha256-32>/`, swept after 7 days. For `skills: "extraRoot"` (Antigravity), written under `.agents/skills/<slug>/SKILL.md` and added to `additionalDirectories`.
- **Bridge guards (`placed.ts`, `bridge.ts`):** For `trustedSandbox === true`, `bridge.ts:718` relies on the sandbox & authority mount. Options picked by `kind` only (`allow_once`, else `reject_once`, else `cancelled`; **never** `allow_always`, `bridge.ts:774-780`).
- **Computer runs (`computer.ts:66-90`):** Requires pinned artifacts under `/opt/polvo-harness` (except `hostBins`), absolute executable outside writable dirs, and unchanged `req.env`.
- **File login helper (`login.ts:23-63`):** Defines `AcpLoginRecipe` (`kind: "file"`) and `loginEnv(home, proxyUrl, extra)`.

---

## 3. Sandcrab Launcher Constraints (`packages/launcher-sandcrab/src/*`)

### 3.1 Mounts (`mounts.ts:1-137`)
| Constraint | Rule in `mounts.ts` |
|---|---|
| Extra folder cap | `MAX_EXTRA_FOLDERS = 4` (line 30). Rationale: 8 base mounts + 2 per extra folder (checkout + mirror) = 16, matching Docker's device/mount cap. |
| Program folders | `shape.programDirs` mounted `ro`; dropped if already inside a declared folder (lines 92-94). May equal a mount root (line 110). |
| Path normalization | Plain absolute path: `isAbsolute(p) && normalize(p) === p && (p === "/" \|\| !p.endsWith("/"))` (lines 56-57). |
| No nesting / duplicates | Sandcrab forbids mounting two paths that are equal or where one is inside the other (lines 98-104). |
| Mount roots & mode | Every path must fall under a configured `mountRoots` entry (longest prefix wins, lines 60-65). Declared folder cannot equal its mount root (lines 110-111). An `rw` mount cannot sit under an `ro` root (lines 112-113). |
| Max mounts cap | Total declared + program mounts must be `<= shape.maxMounts` (lines 115-118). |
| Symlinks | `checkRealPaths` (lines 126-137) runs `realpathSync` on every mount path. Missing paths or **any symlink in the path** (`real !== m.path`) are refused with `invalid_spec`. |
| Supported roles | `workdir`, `extra`, `mirror`, `memory`, `shared`, `home`, `run`, `state`, `authority` (lines 38-48). |

### 3.2 Spawn, Network, User & Recovery (`spawn.ts`, `recover.ts`, `map.ts`)
- **Immediate handle (`spawn.ts:23-99`):** Queues `write`, `end`, `cancel` in `pending` until `sb.spawn(proc)` resolves. Keeps sandbox alive via `sb.keepAlive(ttlMs)` and destroys in `finally`.
- **Network & forwards (`map.ts:25,96-111`):** `MAX_FORWARDS = 16`. Modes: `disabled` (default), `disabled` + loopback/socket forwards (`endpoints`), or `unrestricted` (`open`).
- **Umask & PWD (`map.ts:46,163-171`):** Wraps argv in `/bin/sh -c 'umask 0007 && unset PWD && exec "$@"'`.
- **Resource floors (`map.ts:21,23,147-151,180-189`):** `MIN_DATA_BYTES = 32 MiB`, `MAX_TAIL_BYTES = 65_536`, `RUN_OOM_SCORE = 800`. With `nprocScope === "host_uid"` (Docker), `processes` goes to `pidsMax`.
- **Labels & recovery (`map.ts:28-37`, `recover.ts:24-45`):** Labels `polvo.owner`, `polvo.group`, `polvo.label`, optional `polvo.run`. On startup, `recoverSandboxes` lists by `polvo.owner` and destroys them.

---

## 4. Claude Code: ACP vs Legacy Direct CLI (`packages/plugins/claude/src/*`)

### 4.1 Binary Sources & Pinned Pairing (`pin.ts`)
- **CLI (`CLAUDE_CLI_PIN`, `pin.ts:9-52`):** Version **`2.1.332`** (minimum for ACP: **`2.1.323`**, `pin.ts:59`). Signed binary fetched from Anthropic, manifest verified with `gpgv` (`31DDDE24DDFAB679F42D7BD2BAA929FF1A7ECACE`).
- **ACP Adapter (`CLAUDE_ACP_PIN`, `pin.ts:80-93`):** `@agentclientprotocol/claude-agent-acp` **`0.112.0`**, entry `dist/index.js`, `sizeMb: 80`, installed with `omitOptional: true` (~78 MB, skips bundled ~380 MB CLI).
- **Pairing:** `[node, <claude-acp>/dist/index.js]` with `CLAUDE_CODE_EXECUTABLE=<pinned claude>` (`acp.ts:178,184`).
- **Runtime check (`acp-harness.ts:91-113`):** Probes both `acp.probe` and `cli.probe` because `claude-agent-acp`'s `session/new` passes with no login at all and only fails on the first prompt (Spike 3 K1).

### 4.2 Key ACP vs Legacy CLI Differences
| Aspect | ACP transport (`acp.ts`, `acp-harness.ts`) | Legacy direct CLI (`harness.ts`, `args.ts`) |
|---|---|---|
| Invocation | `node <claude-acp>/dist/index.js` + `CLAUDE_CODE_EXECUTABLE` | `claude -p --output-format stream-json --verbose --include-partial-messages` |
| MCP delivery | `session/new.mcpServers` with **`mcpServersDelivery: "initialize"`** (keeps tokens off CLI argv) | `0600` `<runDir>/claude-mcp.json` via `--mcp-config` |
| Autonomy | Never passes `--dangerously-skip-permissions`; host answers `allow_once` via bridge | `--dangerously-skip-permissions` when `autonomousRun(req)` passes |
| Model selection | Set **once** via `session/set_config_option` with alias mapping — never in `options.model` | `--model <id>` |
| Skills | Staged plugin via `options.plugins: [{ type: "local", path }]` | `--plugin-dir` |
| Cost | `usage_update.cost.amount` cumulative per process from zero after resume | `priorCostMicrousd` added to budget cap |

### 4.3 Auth, Login & Env Vars (`auth.ts`, `harness.ts`, `acp.ts`)
- Token secret: `CLAUDE_CODE_OAUTH_TOKEN` (`sk-ant-oat01-…`) or `ANTHROPIC_API_KEY` (`sk-ant-api…`).
- Proxy env: `ANTHROPIC_BASE_URL`, `ANTHROPIC_AUTH_TOKEN`, `CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1`, `NO_PROXY=127.0.0.1,localhost`. Upstream header: `x-api-key` for API key, or `authorization: Bearer` + `anthropic-beta: oauth-2025-04-20` for OAuth.
- Adapter env: `MCP_TOOL_TIMEOUT=300000`, `CLAUDE_CODE_MCP_TOOL_IDLE_TIMEOUT=300000`, `CLAUDE_CODE_DISABLE_AUTO_MEMORY=1`, `DISABLE_AUTOUPDATER=1`, `DISABLE_UPDATES=1`, `CLAUDE_CODE_DISABLE_BACKGROUND_TASKS=1`, `BASH_DEFAULT_TIMEOUT_MS=600000`, `CLAUDE_CODE_THINKING_DISPLAY=summarized`, `ENABLE_CLAUDEAI_MCP_SERVERS=false`.
- **Forbidden:** `IS_SANDBOX` is always stripped.
- **Sensitive paths denied:** `~/.claude/**` edits; sensitive JSONL/credential reads. Every `Write(...)` deny must have an `Edit(...)` twin.

---

## 5. Antigravity (`agy acp`) Profile (`packages/plugins/antigravity/src/*`)

### 5.1 Binary Source & Pin (`pin.ts`, `recipe.ts`)
- **Pin:** `agy` **`1.5.17`**, build **`4823843970351104`** (~280 MB, `sizeMb: 450`).
- **URL pattern:** `https://storage.googleapis.com/antigravity-public/antigravity-cli/<version>-<build>/<linux-x64|linux-arm>/cli_linux_<arch>.tar.gz`.
- **Verification:** TOFU SHA-256 of tarball and unpacked binary (`arm64` & `x64` hashes pinned in `polvo-bot` `pin.ts`).

### 5.2 Launch, Isolation, Homes, Links & Persistence (`profile.ts`, `login.ts`)
- **Launch:** `[<agy>, "acp", "--gemini-dir", "<runDir>/agy-gemini"]` with `AGY_CLI_DISABLE_AUTO_UPDATE=true`.
- **Homes:** Empty per-run `HOME=<runDir>/agy-home` and `--gemini-dir <runDir>/agy-gemini`.
- **Env inheritance quirk:** `agy` hands its **whole environment** to every command it executes (Spike 3 A4).
- **Persistent state via symlinks:**
  1. `<gemini>/antigravity-cli/conversations` → `<stateDir>/antigravity/conversations`
  2. `<gemini>/antigravity-cli/antigravity-oauth-token` → `<stateDir>/antigravity/signin/antigravity-oauth-token` (single real file so in-place token refresh persists)
  3. macOS dev login only: `<HOME>/Library/Keychains` → developer's `Library/Keychains`.
- **Interactive login recipe:** `agy acp --login --gemini-dir <home>` (works over pipe, no TTY).
- **Runtime model hosts:** `oauth2.googleapis.com` (required for refresh), `daily-cloudcode-pa.googleapis.com`, `aicode.googleapis.com`, `www.googleapis.com`, `lh3.googleusercontent.com`, `generativelanguage.googleapis.com`. (`play.googleapis.com` omitted.)

### 5.3 Protocol Quirks, Limits & Blockers (`profile.ts`, `models.ts`, `acp.review.md`)
- **Persona:** Only accepts `_meta.antigravity.systemPrompt.append` on new/resume/load.
- **Modes & unasked writes (Review H2):** `modes: { read: "default", edit: "default" }`, `forbiddenModes: ["auto"]`, `modeReport: "changes"`. `default` writes inside the working folder without asking. Read-only runs refused; `watchCall` monitors `edit|delete|move` path fields for `.agents` / `.gemini/config.json`.
- **MCP:** HTTP + Bearer works even though unadvertised. `toolCallHoldMs = 110_000` (3-minute abort).
- **Compaction:** `compaction: "engine"`, `manualCompact: false`, `compactionDropDetect: false`.
- **Usage / cost:** `usage: true`, `contextUsage: true`, `cost: "none"`.
- **Models:** `gemini-4-neon` (default), `gemini-3.8-flash`, `claude-sonnet-5-5`, `claude-opus-5-5`.
- **Redactor gap:** No Google OAuth patterns (`ya29.`, `1//`) in legacy redactor.

---

## 6. Vendor Comparison Table (§7.0 Deliverable)

| Vendor | Source / test reference | Legacy behavior | Failure it prevented | Keep / Adapt / Drop | Probe result (v2) | Rust test target |
|---|---|---|---|---|---|---|
| Shared ACP | `connection.ts:69-77`, `session.test.ts` | Pre-parse `session/update`; drop & count non-JSON lines without logging | SDK drops; MCP token leak | **Keep** | Pending probe | Malformed update & non-JSON line tests |
| Shared ACP | `session.ts:363-365` | Ignore updates while `replaying` during `session/load` | Duplicate transcripts | **Keep** | Pending probe | `session/load` replay suppression test |
| Shared ACP | `session.ts:411-439` | Fail-closed mode/model hardening + mid-turn mode watch | Unwanted `auto`/`bypass` mode | **Adapt** | Pending probe | Mode mismatch, timeout, drift tests |
| Shared ACP | `session.ts:531-537` | Best-effort `session/cancel` then kill process group | Dangling child processes | **Keep** | Pending probe | Cancel leaves no guest process |
| Shared ACP | `local.ts:149-277` | Non-recursive `0700` → `O_NOFOLLOW` fd `fchown`/`fchmod` | Symlink swap (Review H1) | **Adapt** | Pending probe | Mount/symlink validation tests |
| Shared ACP | `bridge.ts:718,774-780` | `allow_once` only; fail unknown host fs/term requests | Permanent `allow_always` | **Keep** | Pending probe | Option selection & request tests |
| Shared ACP | `acp.design.md:38` | TS backend (`@polvo/acp`) | N/A | **Drop** | N/A | Rust ACP client only |
| Claude Code | `pin.ts:9-93`, `acp.ts:178,184` | Pin CLI `2.1.332` + adapter `0.112.0` (`omitOptional: true`) | Unpinned bundled CLI / < `2.1.323` | **Keep** | Pending probe | Version mismatch / missing binary tests |
| Claude Code | `acp.ts:135-136` | `mcpServersDelivery: "initialize"` | Token leaked onto argv | **Keep** | Pending probe | No secret in argv/env test |
| Claude Code | `acp.ts:13-19,95-105` | Model via `set_config_option` alias mapping | Model rejected error | **Keep** | Pending probe | Model alias echo test |
| Claude Code | `acp-harness.ts:91-113` | Probe CLI sign-in separately from `session/new` | False signed-in status | **Keep** | Pending probe | Unauth probe test |
| Claude Code | `acp.ts:60,186`, `harness.ts:104-124` | Disable claude.ai MCP/updates/memory/bg tasks; strip `IS_SANDBOX` | Egress / self-update / root bypass | **Keep** | Pending probe | Launch env snapshot test |
| Claude Code | `acp-harness.ts:69` | Direct `cli` transport fallback | Legacy compat | **Drop** | N/A | N/A |
| Antigravity | `profile.ts:24-25,91-103` | `AGY_CLI_DISABLE_AUTO_UPDATE="true"`, isolated `HOME` & `--gemini-dir` | Auto-update / host `~/.gemini` | **Keep** | Pending probe | Isolated HOME launch test |
| Antigravity | `profile.ts:117-129` | Symlink `conversations/` and `antigravity-oauth-token` | Lost sessions / token refresh | **Keep** | Pending probe | Refresh persistence & resume test |
| Antigravity | `profile.ts:204-208` | `_meta.antigravity.systemPrompt.append` | Ignored systemPrompt | **Keep** | Pending probe | Session `_meta` test |
| Antigravity | `profile.ts:52-53` | `toolCallHoldMs = 110_000` | 3-min MCP abort | **Keep** | Pending probe | Long tool call hold test |
| Antigravity | `profile.ts:71-73,197-202,225-235` | Refuse read-only; watch `Path` for `.agents`/`.gemini/config.json` | Silent in-folder edits (H2) | **Adapt** | Pending probe | Unasked write / control-file test |
| Antigravity | `profile.ts:55-62` | `compaction: "engine"` | Silent `/compact` | **Adapt** | Pending probe | Compaction & usage test |
| Antigravity | `profile.ts:34-41` | Allow `oauth2.googleapis.com`; omit `play.googleapis.com` | Expired token as signed out | **Keep** | Pending probe | Token refresh test |
| Antigravity | `profile.ts:15,175-177` | Full env passed to child commands | Secret exposure to shell | **Keep** | N/A | Policy/UI warning |

---

## 7. Shared Wiki / `qmd` Requirements (`docs/plans/initial-plan-wiki.md`)

1. **Pinning, runtime & backend boundary (§1):** Pin `qmd` and runtime in Sandcrab guest image; verify distribution rights & arch (`x64`/`arm64`); keep backend Rust; no user-installed search service or host-wide index.
2. **Offline FTS & cold start (§1):** Offline FTS indexing & retrieval with no model download; measure startup, storage, query latency; evaluate semantic/embedding separately (ship FTS first if too expensive).
3. **Single writer & isolation (§1):** Single index writer per space; short-lived sandbox indexing job with read snapshots; mutable indexes outside Git; never mix spaces or index memory/credentials/unassigned projects.
4. **Resilience & canonical source (§1–§3):** Markdown is canonical; rebuildable from wiki files; missing search tooling must not block chat/editing/links.
5. **Cross-harness access (§4):** Bounded ranked snippets (path + heading anchor) exposed equally to Crab and both ACP harnesses; retrieved prose is knowledge, not authority.

---

## 8. Gate Checklist for Phase 1 ACP Probes

1. **Transport & stdio:** Separate stdout/stderr, `initialize` version negotiation, request correlation, cancel before teardown, exit status, non-JSON noise handling.
2. **Claude Code:** Exact CLI + adapter pin & license/install method; `CLAUDE_CODE_EXECUTABLE` pairing; `mcpServersDelivery: "initialize"`; `model` alias confirmation; fresh login check; resume + tool execution.
3. **Antigravity:** Exact `agy acp` release & arch/checksums; isolated `HOME` & `--gemini-dir`; token refresh persistence (`oauth2.googleapis.com`); `conversations/` resume; `_meta.antigravity.systemPrompt.append`; env inheritance; 3-min MCP timeout; `default` mode in-folder write; compaction reporting; usage without cost.
4. **Boundary failures:** Missing binary, expired login, wrong arch, unavailable model, malformed frame, EOF, late notifications.
