# Local development and testing

This is the current developer guide for running Polvo v2 on one machine. Phase plans and probe reports under `docs/plans/` and `docs/evidence/` stay as history.

## What you can run

| Mode | Command | Use it for |
| --- | --- | --- |
| Browser prototype | `npm run dev` | Atlas Studio UX without a backend |
| Scripted server | `cargo run -p polvo -- serve --runtime scripted --port 4141` | Pairing, spaces, files, plans, proposals, wiki, Overview against deterministic replies |
| Live Crab | `cargo run -p polvo -- serve --runtime live --port 4141` | Real sandbox turns with Docker, `crabd`, and a configured model account |

The production-shaped start command is:

```sh
npm run build
cargo run -p polvo -- serve --runtime live --port 4141
```

Open [http://127.0.0.1:4141](http://127.0.0.1:4141). The server prints a one-time pairing code. Enter that code in the browser, then create or open a Git space.

`serve` is required. `--runtime` is a flag of `serve`, not of the top-level binary.

## Prerequisites

- Node 22.12+ and a current stable Rust toolchain
- For live Crab: Docker, the Sandcrab `crabd` binary, and the `sandcrab/base:0.1.0` template
- A model account in Settings → Credentials, or `SUBQ_API_KEY` in the environment
- Optional wiki semantic search: `POLVO_WIKI_QMD=1` and the `polvo/qmd:2.9.0` image. Full-text search works without qmd.

`crabd` is detected from `SANDCRAB_CRABD` or `~/.sandcrab/dist/current/crabd`. Template directories default to `$SANDCRAB_HOME` or `~/.sandcrab`.

Data lives outside the Git space, in the platform Polvo data directory unless you pass `--data-dir`. Spaces themselves are ordinary local Git repositories.

## First local journey

1. Start the live or scripted server and pair the browser.
2. Create a space. Polvo is the only agent.
3. Attach a project folder from Settings if you want the agent to edit real files.
4. Chat in Workspace. Direct file edits save immediately. Identity changes to `SOUL.md` or `agent.yaml` appear as proposal cards.
5. Ask Polvo to plan consequential work. By default it asks for confirmation; `just do it` dispatches immediately.
6. Open **View plan** to watch child conversations, stop or retry a step, and inspect revision history.
7. Open Overview to see recorded tokens, cache, spend, and active or waiting agents for the selected space.

The standalone Atlas prototype still works when no backend is present. Once the browser is paired to a live or scripted server, Overview and Workspace use that space’s real records.

## Harnesses

Each agent has a `harness` field in `agents/<id>/agent.yaml`:

- `crab` (default): built-in Crab through Sandcrab
- `claude`: Claude Code ACP adapter in the guest
- `antigravity`: `agy acp` in the guest

Change the harness in Settings → Agents. Switching harness warns that later turns continue from a summary.

Vendor harnesses run only inside the sandbox. The guest image does not currently bundle Claude Code or Antigravity. Selecting those harnesses without the pinned adapter installed produces a clear ACP error; Polvo does not silently fall back to Crab.

Pinned probe versions from Phase 1:

- Claude adapter `@agentclientprotocol/claude-agent-acp` `0.112.0` with CLI `2.1.332`
- Antigravity CLI `1.6.1` via `agy acp --gemini-dir ...`

ACP protocol tests use `apps/server/tests/fixtures/fake_acp.py`. Set `POLVO_ACP_COMMAND` only for local fake-process experiments.

## Wiki

Wiki notes live in `wiki/*.md`. Search, backlinks, related notes, create-from-missing-link, and rename preview/apply are available from Workspace. Rename rewrites `[[links]]` and relative Markdown links, then checkpoints the space.

## Verification

```sh
./scripts/check.sh --skip-install
```

That gate runs the web build, `cargo test -p polvo`, unit tests, and Playwright e2e. Live Docker tests stay ignored unless their environment is present.

## Known limits for this local build

- Claude Code and Antigravity still need a guest install of the pinned binaries before a real vendor turn can succeed.
- Guest Git over HTTPS with a space PAT is implemented and covered by denial tests; a live disposable-remote push is still a separate check.
- Subscription quota cards remain labeled preview samples. Token, cache, spend, and activity numbers come from local records.
- Cross-space agent membership is still a Settings prototype and is not yet a durable backend membership model.
- The `live` / `Live` prefix remains in some module names until the mock fallback is fully retired.
