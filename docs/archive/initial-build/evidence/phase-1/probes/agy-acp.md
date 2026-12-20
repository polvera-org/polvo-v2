> Historical build record, not the runbook. For current docs see [docs/README.md](../../../../../README.md).

# Antigravity (`agy acp`) Guest Probe Report

**Status:** **PASS** (live, inside disposable Docker guest container; runtime install only — nothing baked into base image).  
**Date:** 2026-12-19  
**Host / Base image:** macOS `arm64`, Docker Desktop `29.1.3`, `sandcrab/base:0.1.0-arm64` (Debian 13 `aarch64`, `--rm --network=bridge`)

## Binary Source & Verification (Runtime Install Only)

- **Manifest:** `https://antigravity-cli-auto-updater-974169037036.us-central1.run.app/manifests/linux_arm64.json`
  *(Note: earlier `1.5.17-4823843970351104` URL referenced in `polvo-bot` returned HTTP 404; fetched current official manifest.)*
- **Tarball:** `https://storage.googleapis.com/antigravity-public/antigravity-cli/1.6.1-5833254750781440/linux-arm/cli_linux_arm64.tar.gz`
- **Version:** `1.6.1` (`agentInfo.name = "Antigravity ACP Server"`)
- **Integrity:** SHA-512 verified (`sha512sum -c -` → `OK`) against manifest
- **Driver:** Node.js `v22.24.0` installed at runtime in `/tmp/node` (base image lacks `python3`)

## Auth & Isolation

- Interactive login ran inside disposable container `polvo-agy-login` via `AGY_CLI_DISABLE_AUTO_UPDATE=true /tmp/agy acp --login --gemini-dir /auth/agy` with host dir `/tmp/polvo-p1/vendor-auth/agy` (`0700`) mounted at `/auth/agy`.
- Token persisted as `antigravity-cli/antigravity-oauth-token` (`-rw-------`, `582` bytes). No token values, authorization codes, or personal email addresses recorded here.
- Probe ran with isolated `HOME=/tmp/agy-home` and `--gemini-dir /auth/agy` (never touched host `~/.gemini`).

## ACP JSON-RPC Probe Results

| Step | Latency | Observed |
|---|---|---|
| `initialize` | `101 ms` | `protocolVersion: 1`, caps: `loadSession`, `load_session`, `promptCapabilities`, `sessionCapabilities`, `mcpCapabilities`, `auth`, `_meta`; `authMethods`: `oauth-personal`, `gemini-api-key`, `agent-platform` |
| `session/new` | `1492 ms` | `cwd: "/workspace"`, `mcpServers: []`, `_meta.antigravity.systemPrompt.append`; `currentModeId: "default"`, `availableModes: ["default","accept-edits","plan"]` |
| `session/prompt` | `2781 ms` | Exact text `"AGY-ACP-PROBE-OK"`, `stopReason: "end_turn"`, `error: null` |
| `usage_update` | — | `size: 1048576`, `inputTokens: 11383`, `outputTokens: 48`, `thoughtTokens: 39`, `totalTokens: 11431` (no cost field) |
| Shutdown (`stdin.end()`) | `435 ms` | `exit: {c: 0, sig: null}`, `stderr: 0 bytes`, `nonJsonLines: 0` |
| **Total** | **`4814 ms`** | Zero leftover containers (`docker ps -a --filter name=polvo-agy-probe` empty) |

## Findings / Notes

- `update_kinds` observed: `["agent_message_chunk","available_commands_update","session_info_update","usage_update"]`.
- Both camelCase and snake_case capability keys are advertised (`loadSession`/`load_session`, `mcpCapabilities`/`mcp_capabilities`, `sessionCapabilities`/`session_capabilities`).
- `1.6.1` advertises `availableModes: ["default","accept-edits","plan"]` (no `auto` mode observed).
- Token refresh across a separate disposable container was **not** separately exercised yet (this run reused the freshly minted token from the login container in a second container).
