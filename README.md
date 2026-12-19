# Polvo v2 · Interactive web prototype

Run `npm ci` followed by `npm run dev` with Node 22.12+ and open [localhost:3000](http://localhost:3000). `npm run build` type-checks and builds the web app. No auth, backend, account or sandbox required.

Atlas Studio is an example space already working on a launch, not the first-run experience. Chat replies, activity, credentials, usage and history are simulated. No files are written to a real project. Changes persist in this browser; use a private window to try a clean demo.

- Click an agent or file to preview it in the reusable italic tab. Double-click the item or its tab to keep it. The + menu offers the five most recent items and global search. Use the space dropdown to create or switch browser-local spaces.
- Expand an agent with its caret to see up to five recent conversations. **Show more** reveals older threads; **Show less** returns to the latest five. Use the three-dot menu to start a chat or edit the agent.
- In Polvo’s Atlas launch chat, choose **View plan** to open `projects/Atlas/plans/atlas-launch.plan` beside the chat or in a tab when space is tight. Inspect a node for dependencies, files and agent chat. Raw shows the entire Markdown document, including the `polvo:flow` YAML block and Mermaid diagram. Edit and save to redraw it. Execution is simulated; editing does not run agents.
- Drag chats, files and agents into a pane or Shift-click to split. Drag tabs to reorder. Drag a split pane's header to an edge to move it, the middle to swap, or the tab bar to detach it.
- Use the tab actions menu or right-click a tab to group, rename or split. Drag a divider to resize; double-click to reset.
- Search with Cmd/Ctrl+K. Edit Markdown and save with Cmd/Ctrl+S. Try changing Polvo’s color in Settings, or adjust the example subscription fee and check Overview.

- Under Settings → Agents, customize a silhouette or upload an avatar, edit `SOUL.md` visually or as Markdown, and assign skills and services. Try `Create a skill called Release notes: Summarize changes and list migration steps.` in chat to simulate an agent creating a skill for itself.
- **Space access** shares an agent’s identity and personality with selected spaces, not chats, models, skills or credentials. Every space has one main agent. Choose **Set as main** on a replacement before removing the current one.
- Credentials simulates device-wide provider accounts and space-local service access. **Use placeholder values only**: secret inputs are discarded. Switching harnesses shows a handoff warning; the mockup keeps the transcript but never sends it to a provider.

## Server (Phase 1 dev & build)

The Phase 1 Rust server (`polvo`) runs on loopback (`127.0.0.1:4141`) with SQLite persistence, one-time pairing / bearer auth, resumable per-space SSE replay, and a Sandcrab/Docker live runtime (`--runtime live`) plus a deterministic offline runtime (`--runtime scripted`). Plain `npm run dev` still runs the standalone simulated browser prototype.

- **Dev pair:** `npm run dev:all` starts `polvo serve --dev` on `http://127.0.0.1:4141` alongside the Vite dev server on `http://localhost:3000` (with `/api` proxied). Pass extra server flags after `--`, e.g. `npm run dev:all -- --dev-space demo --project /path/to/proj --readonly /path/to/ro`. Repeat `--dev-space`, `--project`, and `--readonly` (matched by index) to register a second dev space for isolation tests.
- **Production build:** `npm run build && cargo build --release -p polvo && ./target/release/polvo serve` builds and embeds `apps/web/dist` directly into the `polvo` binary (no production Node service).
- **Verification:** `./scripts/check.sh` runs the full Phase 1 fixture gate (`npm ci`, `npm run build`, `cargo test -p polvo`, `npm run test:unit`, `npm run test:e2e`, plus absence checks for `polvo-bot`, `host-sandbox`, and `sandcrab-guest`). See [docs/evidence/phase-1/gate.md](docs/evidence/phase-1/gate.md) for live and blocked probe results, and [docs/evidence/phase-1/browser-fixtures.md](docs/evidence/phase-1/browser-fixtures.md) for browser test prerequisites.
- **Optional sibling override:** See [docs/dev/sandcrab-override.md](docs/dev/sandcrab-override.md).

## Implementation handoff

Start with the [product decisions and phase map](docs/plans/initial-plan.md), then the [orchestrator handoff](docs/plans/implementation-handoff.md). Continue from this frontend and Phase 1 Rust server; Phase 2+ features (Git space writer, full settings/workspace integration, proposals, DAG orchestration, vendor ACP adapters, Overview queries) remain in progress. Sandcrab is the pinned Rust dependency; `polvo-bot` is for study only.

## Prototype provenance
The React prototype lives in `apps/web/src`. Its `character/` sources and favicon use the silhouette engine from `polvo-bot` v0.5.5 (`f20aedb0`), plus the crab shape from `feat/crab-character` (`1ef049d9`) and UI tokens from `a78809d5` (AGPL-3.0-only; see [license](apps/web/src/character/LICENSE)). Imports were adapted for local use.
