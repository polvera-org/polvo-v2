> Historical build record, not the runbook. For current docs see [docs/README.md](../../../../../../README.md).

# Phase 1 Probe: `qmd` Guest Image (`polvo-probe/qmd:test`)

**Date:** 2026-12-19  
**Base revision:** `e43efa6`  
**Base image:** `sandcrab/base:0.1.0-arm64` (`b5bc9f5c64cb` — Debian GNU/Linux 13 `trixie`, `aarch64`, glibc 2.41)  
**Package:** `@tobilu/qmd@2.9.0` (`MIT`) on **Node.js `v22.24.0` (`MIT`)** — **not** bundled Bun (`LGPL-2.0` via statically linked JavaScriptCore)  
**Status:** **PASS** (builds cleanly, runs offline with `--network=none`, no model downloads required for FTS5/BM25 search)

## Build Approach

See [Dockerfile](file:///Users/nicolas/workspace/code/polvera-org/polvo-v2/docs/archive/initial-build/evidence/phase-1/probes/qmd/Dockerfile).

- Uses a multi-stage build with `node:22-bookworm-slim` as `qmd-builder`.
- First attempt directly inside `sandcrab/base:0.1.0-arm64` (without build tools) failed during `npm install -g @tobilu/qmd@2.9.0` because `tree-sitter-javascript` invokes `node-gyp-build` and requires Python:
  ```text
  npm error path /usr/local/lib/node_modules/@tobilu/qmd/node_modules/tree-sitter-javascript
  npm error command sh -c node-gyp-build
  npm error gyp ERR! find Python Could not find any Python installation to use
  ```
- Moving `python3`, `make`, `g++`, and `npm install -g @tobilu/qmd@2.9.0` into `qmd-builder` keeps the final image free of build toolchains, `npm`, and npm caches. Only `/usr/local/bin/node`, `/usr/local/lib/node_modules/@tobilu/qmd`, and the `/usr/local/bin/qmd` symlink are copied onto `sandcrab/base:0.1.0-arm64`.
- Build command (31.7 s total, not pushed):
  ```sh
  docker build -t polvo-probe/qmd:test docs/evidence/phase-1/probes/qmd
  ```

## Image Sizes & Delta

| Image | `docker images` (unpacked) | `docker inspect .Size` (manifest/layers) |
| :--- | ---: | ---: |
| `sandcrab/base:0.1.0-arm64` | **324 MB** | 75,936,531 B (~72.4 MiB) |
| `polvo-probe/qmd:test` | **807 MB** | 197,317,523 B (~188.2 MiB) |
| **Delta** | **+483 MB** | **+121,380,992 B (~115.8 MiB)** |

Layer delta (`docker history polvo-probe/qmd:test`):
- `/usr/local/bin/node` (Node.js v22.24.0): **122 MB**
- `/usr/local/lib/node_modules/@tobilu/qmd`: **239 MB**
- Symlink `/usr/local/bin/qmd`: **16.4 kB**

Top `@tobilu/qmd/node_modules` disk consumers inside the container:

| Package | Size |
| :--- | ---: |
| `tree-sitter-typescript` | 44 M |
| `node-llama-cpp` | 43 M |
| `better-sqlite3` | 27 M |
| `typescript` | 23 M |
| `@node-llama-cpp` | 21 M |
| `tree-sitter-rust` | 15 M |
| `@modelcontextprotocol` | 8.4 M |
| `zod` | 8.2 M |
| `tree-sitter-python` | 7.3 M |
| `tree-sitter-javascript` | 6.6 M |

## Offline Probe (`--network=none`)

Tested with a synthetic 7-file linked Markdown wiki corpus under `/tmp/wiki` (`index.md`, `architecture.md`, `sandcrab-runtime.md`, `acp-protocol.md`, `wiki-search.md`, `security-model.md`, `docs/changelog.md`). No GGUF models were downloaded and no network interface was attached.

| Step | Command | Elapsed | Result |
| :--- | :--- | ---: | :--- |
| Container + process cold start | `docker run --rm --network=none polvo-probe/qmd:test qmd --version` | **290.1 ms** | `qmd 2.9.0 (aa247d0)` |
| In-container cold start | `qmd --version` | **65.4 ms** | `qmd 2.9.0 (aa247d0)` |
| Add collection + initial FTS5 index | `qmd collection add /tmp/wiki --name wiki` | **91.5 ms** | `Indexed: 7 new, 0 updated, 0 unchanged, 0 removed` |
| Re-index (unchanged) | `qmd update` | **82.7 ms** | `Indexed: 0 new, 0 updated, 7 unchanged, 0 removed` |
| Offline BM25 search (CLI) | `qmd search "BM25 offline" --full-path -n 3` | **72.7 ms** | Ranked snippets with path, line, title, score (`51%`, `50%`) |
| Offline BM25 search (JSON) | `qmd search "OAuth tokens" --format json --full-path -n 3` | **73.3 ms** | Structured JSON with `score`, `file`, `line`, `title`, `snippet` |
| Offline BM25 search (CLI) | `qmd search "deny-by-default egress" --full-path -n 3` | **72.3 ms** | Ranked snippets with path, line, title, score (`61%`, `61%`) |
| Index status | `qmd status` | **115.7 ms** | `220.0 KB` SQLite index, `7 files indexed`, `0 embedded` |

Sample JSON search output:
```json
[
  {
    "score": 0.74,
    "file": "/tmp/wiki/acp-protocol.md",
    "line": 3,
    "title": "ACP Protocol Integration",
    "snippet": "@@ -2,3 @@ (1 before, 0 after)\nVendor coding agents communicate over the Agent Client Protocol (ACP) stdio transport.\nSee [[architecture]] and [[security-model]] for credential handling rules: never extract or proxy OAuth tokens.\n"
  }
]
```

## Quirks & Findings

1. **Debian glibc base avoids musl issues:** `sandcrab/base:0.1.0-arm64` is Debian 13 (glibc 2.41), so `node:22-bookworm-slim` (glibc 2.36) compiled native addons (`better-sqlite3`, `tree-sitter-*`) ran forward-compatibly with zero runtime linker errors.
2. **Build-time toolchain required for `tree-sitter-javascript`:** `npm install -g @tobilu/qmd` cannot succeed directly on `sandcrab/base:0.1.0-arm64` without `python3` / `make` / `g++` (solved cleanly via the multi-stage Dockerfile).
3. **`node-llama-cpp` is a hard dependency (~64 MB total):** It is listed under `dependencies` (not `optionalDependencies`) in `@tobilu/qmd@2.9.0`, so `node-llama-cpp` + `@node-llama-cpp` install even if only FTS5/BM25 search is used. It does **not** download model weights at install or `qmd search` time.
4. **No runtime network dependency for FTS5:** `qmd collection add`, `qmd update`, `qmd search`, and `qmd status` all succeed cleanly under `--network=none`. Only `qmd pull` / `qmd embed` / hybrid `qmd query` require GGUF models (`embeddinggemma-300M-GGUF`, `Qwen3-Reranker-0.6B-Q8_0-GGUF`, `qmd-query-expansion-1.7B-gguf`).
5. **Default index location:** Even though the container runs as `root` (`User=`), `HOME` in `sandcrab/base:0.1.0-arm64` points to `/home/sandcrab`, so `qmd` defaults to `/home/sandcrab/.cache/qmd/index.sqlite`.
6. **License compliance:** Image uses Node.js 22 (`MIT`) + `@tobilu/qmd` (`MIT`); Bun (`LGPL-2.0` static JSC) is not present.
