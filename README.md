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

- `npm run dev:all` starts the local Rust server (`polvo serve --dev`) on `http://127.0.0.1:4141` alongside the Vite dev server on `http://localhost:3000` (with `/api` proxied). Pass extra server flags after `--`, e.g. `npm run dev:all -- --dev-space demo --project /path/to/proj --readonly /path/to/ro`.
- Repeat `--dev-space`, `--project`, and `--readonly` (matched by index) to register a second dev space for isolation tests.
- `npm run build && cargo build --release -p polvo` builds and embeds `apps/web/dist` into the `polvo` binary.
- `cargo test -p polvo`, `npm run test:unit`, and `npm run test:e2e` run server, unit, and Playwright tests.
- See [docs/dev/sandcrab-override.md](docs/dev/sandcrab-override.md) for optional local Sandcrab overrides.

## Implementation handoff

Start with the [product decisions and phase map](docs/plans/initial-plan.md), then the [orchestrator handoff](docs/plans/implementation-handoff.md). Continue from this frontend. Sandcrab is the planned Rust dependency; `polvo-bot` is for study only. No Rust service or production persistence is implemented yet.

## Prototype provenance
The React prototype lives in `apps/web/src`. Its `character/` sources and favicon use the silhouette engine from `polvo-bot` v0.5.5 (`f20aedb0`), plus the crab shape from `feat/crab-character` (`1ef049d9`) and UI tokens from `a78809d5` (AGPL-3.0-only; see [license](apps/web/src/character/LICENSE)). Imports were adapted for local use.
