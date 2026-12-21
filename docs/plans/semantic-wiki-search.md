# Semantic wiki search

Issue #5. Agents and users find the right wiki note when they use other words than the note.

## What the code does today

- `WikiIndexManager` in `wiki/index.rs` owns search. `wiki_search` (agents), `GET …/wiki/search` (the search box) and every reindex go through it.
- Full-text search is SQLite FTS5. The query joins its words with AND, so a question in other words finds nothing: 0 of the 25 test questions.
- `POLVO_WIKI_QMD=1` starts a new `polvo/qmd` container for every search and runs `qmd search`, which is keyword search too. The image is built by hand and pinned to arm64. `docs/dev/local.md` calls it semantic.
- The whole FTS index is rebuilt after a UI save, a rename, a turn that changed `wiki/`, and each load of a space. It takes milliseconds.
- qmd 2.9.0 needs Node 22 and native modules. The sandbox image has Node 26 and no compiler, so `better-sqlite3` cannot install there. On Node 22 its prebuilt binary installs, and tree-sitter's native builds can be skipped: qmd only uses the WebAssembly grammars.
- `qmd mcp` speaks MCP over stdio with no handshake. Its `query` tool takes a plain query (expanded by a 1.7B model, reranked by a 0.6B model) or typed `lex`/`vec` searches. `qmd update` rereads every file but writes only changed notes; `qmd embed` embeds only notes without vectors.

## Measurements

Test wiki: `apps/server/tests/fixtures/wiki_search`, 16 notes and 25 questions worded unlike the notes. Docker Desktop on an M-series Mac, 8 CPUs, no GPU in the container.

| Search | Right note first | In the top 3 | Warm latency |
| --- | --- | --- | --- |
| FTS, words joined with AND (before) | 0 | 0 | under 1 ms |
| FTS, words joined with OR | 16 | 22 | under 1 ms |
| qmd `lex` + `vec`, no reranking | 24 | 25 | 10–50 ms, 2 s for the first query |
| qmd with query expansion | 24 | 25 | 5 s per new query, 50–60 s for the first |
| qmd with expansion and reranking | 24 | 25 | 10 s more per new query |

- Models: embedding 334 MB, reranker 639 MB, expansion 1.28 GB.
- Image with the embedding model: 470 MB to download, 1.3 GB on disk.
- One running qmd: 560 MB of memory.
- First index and embedding of the 16 notes: 2 s.

Through Polvo, with the built image (`cargo test -p polvo --test wiki_search_measure -- --ignored --nocapture`):

| Search | Right note first | In the top 3 | Warm latency |
| --- | --- | --- | --- |
| Full-text, OR | 16 | 22 | median 0.8 ms, max 2 ms |
| qmd | 24 | 25 | median 13 ms, max 1.4 s (the first query, which loads the model) |

- qmd starts and answers its first search 0.5 to 0.6 s after a cold start of its container.
- **Target:** a warm qmd search takes under 100 ms at the median, and no search takes 2 s, the first one included. The measurement test fails when qmd misses it.
- A new note, written and reindexed as after a turn, is found by meaning 1.7 s later.
- The one miss of both qmd runs: "who pays back my train ticket" ranks `customer-refunds.md` over `expense-policy.md`.

## Decisions

1. **qmd runs in a container, from an image Polvo builds on demand.** `images/qmd/Dockerfile` is Node 22, qmd 2.9.0 and the embedding model. The base image and the model are pinned by checksum. qmd pins its direct dependencies, but ships no lockfile, so npm resolves the others at build time. Polvo builds it as `polvo/qmd:2.9.0-embed` with `docker build` and that file as input. Docker is already required for sandboxes, on macOS and on Linux. On the host, qmd would need Node 22 and a compiler that a user may not have. The price is CPU only, which decision 3 makes cheap.
2. **One qmd per space, over stdio.** At the first search in a space, Polvo starts `docker run -i --rm --network=none … qmd mcp`, keeps the pipe, and waits up to 2 s so that qmd answers that search too. qmd indexes `.md` and `.markdown` notes, like full-text search. The index is in `<data>/wiki-index/<space>/qmd/`, so each space has its own. No port and no network: notes and queries stay on the machine. When Polvo stops, its end of the pipe closes, qmd exits and Docker removes the container.
3. **Search is `lex` + `vec`, without expansion or reranking.** On the test set, expansion and reranking add no hit, cost 5 to 15 s per new query on CPU, and need 1.9 GB more models. The issue asked for query expansion; the measurement says no. Revisit if a larger wiki shows misses.
4. **Index updates use qmd's own update.** `reindex_space`, already called after every change, also runs `qmd update && qmd embed` in the running container, in the background. A qmd that is not running is not started for this: it updates its index when it starts. One update runs at a time per space; changes during an update cause one more. Only changed notes are written and embedded.
5. **Install is a button.** `POST /api/v1/wiki-search/install` starts the build; `GET /api/v1/wiki-search` says `not_installed`, `installing` with the step, `ready` or `failed` with the error, and the download size. Settings › Space shows it, and the page asks again each second while it installs, like the sign-in does. The step shown never goes back, although BuildKit runs steps in parallel. The file `<data>/wiki-index/qmd-image` records that this Polvo has it. Nothing downloads without the button.
6. **Full-text search is the fallback, and FTS joins words with OR.** When qmd is not installed, still starting, or fails, the search runs on FTS. The response says which: `backend` is `qmd` or `sqlite_fts`, and `status` is the state of qmd. The agent's tool returns both. OR lifts FTS from 0 to 16 of 25.
7. **A qmd that stops answering is stopped.** After 10 s without an answer, or if it exits, Polvo removes the container and searches use FTS. It starts again a minute later, at the next search. A query that qmd refuses falls back for that search only.
8. **Delete** `POLVO_WIKI_QMD`, the per-search container, the probe image name and the "semantic" line in `docs/dev/local.md`.

## Steps

- [x] Plan.
- [x] Dockerfile, `wiki/qmd.rs`: install, one process per space, search, update, fallback.
- [x] FTS with OR.
- [x] Endpoints, types, contract and `CHANGES.md`.
- [x] Server tests with a fake `docker`: not installed, install, search through qmd, a new note found after its update, fallback on failure.
- [x] Web: Settings › Space › Wiki search, and the search box says which search ran.
- [x] Docs: `docs/dev/local.md`, `docs/architecture.md`.
- [x] Measure again through Polvo with the real image.

## Not here

Removing the image from the UI, a GPU, other embedding models, and indexing notes edited outside Polvo before the next load of the space.
