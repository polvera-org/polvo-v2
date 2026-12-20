> Historical build record, not the runbook. For current docs see [docs/README.md](../../../../../README.md).

# Phase 1 Probe — Claude Code ACP (`@agentclientprotocol/claude-agent-acp`)

**Date:** 2026-12-19  
**Base revision:** `6d3adb2` on `main`  
**Result:** **PASS** (`CLAUDE-ACP-PROBE-OK` received, `stopReason: "end_turn"`, `exit=0`)

> **Auth & licensing note:** This probe authenticated exclusively with `ANTHROPIC_API_KEY` passed into a disposable `--rm --network=bridge` container from `../.env` — **no `claude.ai` OAuth login** was used. All runtimes and proprietary Anthropic binaries were installed **at runtime only** inside the disposable container; nothing was baked into a Docker image.

---

## 1. Environment & Runtime Install (Disposable Container)

- **Image:** `sandcrab/base:0.1.0-arm64` (`Debian GNU/Linux 13 (trixie)`, `aarch64`, glibc)
- **Pre-installed tools:** `curl`, `tar`, `xz`, `git` (`node`, `npm`, `python3`, `wget`, `gpgv` absent)
- **Container flags:** `--rm --name polvo-claude-probe --network=bridge`
- **Launch:** `node /tmp/acp/node_modules/@agentclientprotocol/claude-agent-acp/dist/index.js` with `cwd: "/workspace"`

| Component | Source | Version | Size | Install time |
| --- | --- | --- | --- | --- |
| `node` / `npm` | `https://nodejs.org/dist/latest-v22.x/` (`linux-arm64.tar.xz`) | `v22.24.0` / `10.9.9` | — | `3s` |
| `@agentclientprotocol/claude-agent-acp` | npm (`--omit=optional`, 107 packages) | `0.112.0` | `83 MB` (`node_modules`) | `6s` |
| `claude` CLI | `https://claude.ai/install.sh` (pinned `2.1.332`) | `2.1.332 (Claude Code)` | `368 MB` | `16s` |

Installed binary path inside guest: `/home/sandcrab/.local/share/claude/versions/2.1.332`.

---

## 2. Environment Variables Passed (Names Only)

`IS_SANDBOX` was explicitly **unset** (`isSandboxPresent: false`). No secret values were printed, logged, or written to disk.

- `ANTHROPIC_API_KEY` *(loaded from `../.env` into container env only)*
- `CLAUDE_CODE_DISABLE_AUTO_MEMORY` (`1`)
- `CLAUDE_CODE_DISABLE_BACKGROUND_TASKS` (`1`)
- `CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC` (`1`)
- `CLAUDE_CODE_EXECUTABLE` (`/home/sandcrab/.local/share/claude/versions/2.1.332`)
- `CLAUDE_CODE_THINKING_DISPLAY` (`summarized`)
- `DISABLE_AUTOUPDATER` (`1`)
- `DISABLE_UPDATES` (`1`)
- `ENABLE_CLAUDEAI_MCP_SERVERS` (`false`)
- `HOME` (`/tmp/claude-home`)
- `NO_PROXY` (`127.0.0.1,localhost`)
- `PATH`
- `TMPDIR` (`/tmp`)

---

## 3. JSON-RPC 2.0 Handshake & Response Highlights (Sanitized)

### `initialize` (`216 ms`)
- **Request:** `protocolVersion: 1`, `clientCapabilities: { fs: { readTextFile: false, writeTextFile: false }, terminal: false }`, `clientInfo: { name: "polvo-probe", version: "1" }`.
- **Response:**
  - `protocolVersion: 1`
  - `agentInfo`: `{ name: "@agentclientprotocol/claude-agent-acp", title: "Claude Agent", version: "0.112.0" }`
  - `agentCapabilities`: `loadSession: true`, `promptCapabilities: { image: true, embeddedContext: true }`, `mcpCapabilities: { http: true, sse: true, acp: true }`, `auth: { logout: {}, status: {} }`, `providers: {}`, `sessionCapabilities`: `additionalDirectories`, `close`, `delete`, `fork`, `list`, `options`, `resume`, `status`, `systemPrompt.mode.override`, `title`
  - `agentCapabilities._meta`: `{ claudeCode: { promptQueueing: true }, authStatus: {} }`
  - `authMethods: []`
  - `_meta`: `{ steering: { supported: true } }`

### `session/new` (`171 ms`)
- **Request:** `cwd: "/workspace"`, `mcpServers: []`, `_meta.claudeCode.options`: `{ settingSources: [], allowDangerouslySkipPermissions: false, mcpServersDelivery: "initialize", strictMcpConfig: true }`.
- **Response:**
  - `sessionId`: `6fd8d8fe-602b-46b9-9266-cfbae9eaafff`
  - `modes`: `currentModeId: "auto"`; `availableModes`: `default`, `acceptEdits`, `plan`, `auto`
  - `configOptions`:
    - `model` (`category: "model"`, `currentValue: "default"`): `default` (Opus), `opus` (Opus 5.5), `fable` (Fable 5.2), `sonnet` (Sonnet 5.5), `haiku` (Haiku 5.5)
    - `effort` (`category: "thought_level"`, `currentValue: "default"`): `default`, `low`, `medium`, `high`, `xhigh`, `max`
    - `fast` (`category: "speed"`, `currentValue: "off"`): `off`, `on`
    - `ultracode` (`category: "model_config"`, `currentValue: "off"`): `on`, `off`
    - `mode` (`category: "mode"`, `currentValue: "auto"`): `default`, `acceptEdits`, `plan`, `auto`

### `session/prompt` (`1384 ms`)
- **Prompt:** `"Reply with the exact text CLAUDE-ACP-PROBE-OK and nothing else. Do not call any tools."`
- **Assistant text (`agent_message_chunk`):** `"CLAUDE-ACP-PROBE-OK"`
- **Result:**
  - `stopReason`: `"end_turn"`
  - `usage`: `{ inputTokens: 2, outputTokens: 20, cachedReadTokens: 0, cachedWriteTokens: 16135, totalTokens: 16157 }`
  - `_meta.quota.model_usage`: `[{ model: "claude-opus-5-5", token_count: { totalTokens: 16157, inputTokens: 2, cachedInputTokens: 0, cachedWriteTokens: 16135, outputTokens: 20, reasoningOutputTokens: 0 } }]`
- **Streaming `usage_update` notifications (3):**
  - Final update: `{ used: 16157, size: 1000000, cost: { amount: 0.081083, currency: "USD" }, _meta: { "_claude/origin": { kind: "human" }, "_claude/model": "claude-opus-5-5" } }`
- **Other notifications (4):** `_auth/status_update`, `auth/status_update`, `available_commands_update` (×2).
- **Non-JSON stdout lines:** `0`.

---

## 4. Timings & Exit Status

| Phase | Duration |
| --- | --- |
| `initialize` | `216 ms` |
| `session/new` (internal `sdk-initialize`: `156 ms`) | `171 ms` |
| `session/prompt` | `1384 ms` |
| Clean shutdown (`stdin.end()`) | `11 ms` |
| **Total driver wall time** | **`1784 ms`** |

- **Exit status:** `code: 0`, `signal: null`.

---

## 5. Quirks & Observations

1. **Starts in `auto` mode by default:** Both `modes.currentModeId` and `configOptions[id=mode].currentValue` default to `"auto"`. Confirms Polvo's fail-closed hardening (`session/set_mode` to `"default"` or `"acceptEdits"`) is mandatory before sending prompts.
2. **Duplicate auth notification methods:** Adapter emits both `_auth/status_update` and `auth/status_update` right after `initialize`.
3. **Title generation stderr noise on fast close:** Closing `stdin` immediately after `end_turn` logs a benign stderr line: `failed to generate a session title: Error: Query closed before response received`. Did not affect exit code (`0`) or prompt result.
4. **`authMethods: []`:** Adapter returned an empty `authMethods` array on `initialize` (with `ANTHROPIC_API_KEY` set).
5. **Prompt cache overhead & default model:** Even a trivial prompt resolved to `claude-opus-5-5` with `cachedWriteTokens: 16135` (`$0.081083` reported in `usage_update.cost`). For probes/lightweight turns, explicitly setting `model` via `session/set_config_option` (e.g. `haiku`) will avoid Opus-level token cost.
6. **Binary footprint:** `claude` CLI `2.1.332` is `368 MB` on `aarch64` Linux; `--omit=optional` keeps `@agentclientprotocol/claude-agent-acp@0.112.0` down to `83 MB` by skipping the SDK's duplicate bundled CLI.
7. **System `gpgv` absent in base image:** Signature verification of Anthropic's release manifest inside the guest would require installing `gpgv` or verifying on the host before staging.

---

## 6. Cleanup Verification

`docker ps -a --filter name=polvo-claude-probe` returned **0 containers** after exit.
