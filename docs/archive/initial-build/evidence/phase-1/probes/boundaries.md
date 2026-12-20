> Historical build record, not the runbook. For current docs see [docs/README.md](../../../../../README.md).

# Phase 1 Wave 4 — Boundary Probes

**Base revision:** `e43efa6` on `main` (Sandcrab pinned at `d616b4c06034d88e441772438627055faa7573aa`)
**Test file:** [sandbox_boundaries_live.rs](file:///Users/nicolas/workspace/code/polvera-org/polvo-v2/apps/server/tests/sandbox_boundaries_live.rs) (`#[ignore]` integration test suite)
**Command:**

```bash
set -a && source ../.env && set +a && cargo test -p polvo --test sandbox_boundaries_live -- --ignored --test-threads=1 --nocapture
```

**Overall result:** 4 passed, 1 failed (`probe_provider_openrouter` — HTTP 401 `API key expired.` from OpenRouter). Total runtime: `10.99s`.

---

## 1. `backend_capabilities` (Docker + libkrun)

| Capability | Docker | libkrun |
| --- | --- | --- |
| `hardware_isolated` | `false` | `true` |
| `multi_tenant_safe` | `false` | `false` |
| `supports_snapshots` | `false` | `false` |
| `supports_host_dir_mounts` | `true` | `true` |
| `supports_forwards` | `true` | `true` |
| `supports_host_mounts` | `true` | `true` |
| `supports_tmp_options` | `true` | `true` |
| `supports_process_limits` | `true` | `true` |
| `mount_identity_checked` | `false` | `false` |
| `nproc_scope` | `HostUid` | `Sandbox` |
| `supports_sync` | `false` | `false` |

### libkrun status: **PASS (working against `d616b4c`)**

- Helper: `~/.sandcrab/bin/sandcrab-krun` (with `sandcrab-krun.pin.json` matching SHA-256)
- Pinned libs verified (`verify_pins=true`):
  - `libkrun`: `~/.sandcrab/artifacts/libkrun/1.19.8/libkrun.1.dylib`
  - `libkrunfw`: `~/.sandcrab/artifacts/libkrun/1.19.8/libkrunfw.5.dylib`
  - `netstack`: `~/.sandcrab/artifacts/libkrun-net/gvproxy-0.9.0/gvproxy` (`Gvproxy`)
- Real microVM spawn + exec (`echo KRUN-OK && uname -a`):
  - Latency: `8.75s` (cold boot)
  - Exit code: `0`
  - Output: `KRUN-OK` / `Linux sc-180240f8 6.12.115 #1 SMP Wed Nov 11 04:20:12 PM CET 2026 aarch64 GNU/Linux`

---

## 2. Staged layout & mounts (Docker)

Result: **PASS**

- **Staged layout** (`/workspace/skills` RO, `/workspace/memory` RW, `/workspace/proj-a` RW, `/workspace/proj-b` RW):
  - Read `/workspace/skills/SKILL.md`: `exit=0`, `# Probe skill\n`.
  - Write `/workspace/skills/write-test.txt`: `exit=2`, `/bin/sh: 1: cannot create /workspace/skills/write-test.txt: Read-only file system`.
  - Write `/workspace/memory/note.txt`: `exit=0`, visible on host (`MEM-OK\n`).
  - Write `/workspace/proj-a/a.txt`: `exit=0`, visible on host (`PROJ-A-OK\n`).
  - Write `/workspace/proj-b/b.txt`: `exit=0`, visible on host (`PROJ-B-OK\n`).
- **Nested mount refusal:**
  - Mounting `proj-a` at `/workspace/proj-a` and `proj-a/nested` at `/workspace/proj-a/nested` failed with:
    `mount '<host>/proj-a/nested' not allowed: it is equal to or nested with '/workspace/proj-a'; mounts of one sandbox must be disjoint`
- **Symlink mount behavior:**
  - Symlink **inside** an allowed RW root (`proj-a/link-to-target` → `real-target`): refused at spawn/policy resolution with `not allowed: it is not beneath an allowed mount root`.
  - Symlink **as** a `MountRoot`: `MountPolicy::new(symlink_root)` canonicalizes the stored root to `real-target`, and `policy.resolve(symlink_root)` subsequently refuses the symlink path itself (`not allowed: it is not beneath an allowed mount root`).
- **Mount cap (`MAX_SANDBOX_MOUNTS = 16`):**
  - 16 disjoint mounts: `ALLOWED (16)`
  - 17th mount (`m-16`): refused with `mount '<host>/proj-b/m-16' not allowed: too many mounts (cap: 16)`.

---

## 3. Guest → broker reachability & `netguard` (Docker)

Result: **PASS**

- **`NetworkPolicy::Disabled` + `SandboxConfig::forward(51462)` + `serve_forwards_with`:**
  - Host dummy HTTP server on `127.0.0.1:51462` returned `BROKER-OK-77`.
  - Guest `curl -sS --max-time 5 http://127.0.0.1:51462/`: `exit=0`, stdout `"BROKER-OK-77"`.
  - `forward_stats`: `accepted: 1, refused: { no_listener: 0, cap: 0, unclaimed: 0, rejected: 0 }`.
  - Direct egress check (`curl -sS --max-time 3 https://example.com/`): `curl: (6) Could not resolve host: example.com`.
- **`NetworkPolicy::Unrestricted` (separate sandbox, `netguard` active):**
  - `curl -sS --max-time 4 http://host.docker.internal:51462/`: `exit=7` (`Could not connect to server`).
  - `curl -sS --max-time 4 http://169.254.169.254/latest/meta-data/`: `exit=7` (`Could not connect to server`).
  - `/proc/net/route` confirms IPv4 reject/blackhole routes installed by `netguard`:
    - `169.254.0.0/16` (`0000FEA9`, flags `0201`)
    - `192.168.65.254/32` (`FE41A8C0`, flags `0205` — Docker Desktop `host.docker.internal`)
  - **Note on LAN exposure:** `eth0` is `172.17.0.2/16` with default gateway `172.17.0.1` (`010011AC`). Standard Docker bridge networking applies outside the two `netguard`-blocked IPv4 targets; `netguard` is IPv4-only and does not isolate arbitrary LAN subnets.

---

## 4. Git & worktree metadata in guest (Docker)

Result: **PASS (with expected worktree caveat)**

- `git` is installed in `sandcrab/base:0.1.0-arm64`: `/usr/bin/git`, `git version 2.47.3`.
- Primary repo (`/workspace/repo`):
  - `git status --short --branch`: `exit=0`, `## main`.
  - `git worktree list`: `exit=0`, shows `/workspace/repo` at `[main]` and the linked worktree using its **absolute host path** marked `prunable` (`/private/var/folders/.../wt  061f579 [probe-wt] prunable`).
- Linked worktree (`/workspace/wt`):
  - `.git` file contains the host's absolute path: `gitdir: /private/var/folders/.../repo/.git/worktrees/wt`.
  - `git status --short --branch`: **fails** (`exit=128`), `fatal: not a git repository: /private/var/folders/.../repo/.git/worktrees/wt`.
- **Implication for Polvo:** Linked git worktrees mounted at a different guest path than their host path will break `git` commands inside the guest unless mounted at matching paths or converted to relative gitdir paths (or using a cloned/non-worktree checkout).

---

## 5. Provider availability from Rust

| Provider | Status | Details |
| --- | --- | --- |
| SubQ | **PASS** (prior waves) | Proven live in Wave 2/3 (`live_docker.rs`). |
| OpenRouter | **PASS (live)** | `ProviderArg::Openrouter` (`base_url=https://openrouter.ai/api/v1`, `wire=OpenAiChat`, `model=openai/gpt-4o-mini`, `max_tokens=16`): `3046 ms`, `stop_reason=end_turn`, `usage=24/6` tokens, `cost_nanousd=7200` (`$0.0000072`), `text="OPENROUTER-OK"`. No key values logged. |
| OpenCode Go | **PASS (live)** | `ProviderArg::OpencodeGo` (`base_url=https://opencode.ai/inference/go/openai/v1`, `wire=OpenAiChat`, `model=kimi-k3.1-pro`, `max_tokens=16`): `2264 ms`, `stop_reason=max_tokens` (reasoning consumed 16-token cap), `usage=110/16` tokens, `cost_nanousd=0`. Accepts `OPENCODE_API_KEY` or `OPENCODE_GO_API_KEY`. No key values logged. |

---

## Cleanup check

`docker ps -a --filter name=sandcrab` after the probe suite finished showed **zero** leftover containers created by these probes. (Two pre-existing containers from before this run — `sandcrab-ab3209f35e51` exited and `sandcrab-ab3209f35e51-relay` up — were left untouched.)
