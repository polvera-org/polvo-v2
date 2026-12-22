# Polvo v2

Polvo is a local agent workspace: one Rust binary serves the React app, Git spaces hold agents and wiki notes, and Crab runs inside Sandcrab. The browser talks to that local server; without it the page asks you to start Polvo.

Install with the curl command in [docs/install.md](docs/install.md). For contributor setup, see [docs/dev/local.md](docs/dev/local.md). To find your way in the code, see [docs/architecture.md](docs/architecture.md).

## Install

```sh
curl -fsSL https://github.com/polvera-org/polvo-v2/releases/latest/download/install.sh | sh
polvo
```

The installer supports macOS Apple Silicon and Linux x86_64. It asks whether to install a login service: systemd on Linux, or a LaunchAgent on macOS. Typing `polvo` starts the live server on [http://127.0.0.1:4141](http://127.0.0.1:4141) and opens that address in your browser. The first time, it opens a link with a one-time pairing code, so you only choose a password; [docs/install.md](docs/install.md#first-run) walks through the rest. Use `--runtime scripted` for deterministic replies without Docker or a model account.

Uninstall with `./uninstall.sh` from an extracted release tarball. Spaces, attached projects, and the Polvo data directory stay in place.

## Local server from source

```sh
npm ci
npm run build
cargo run -p polvo
```

That starts the live server and opens [http://127.0.0.1:4141](http://127.0.0.1:4141). The first time, it opens a link with the pairing code, so you only choose a password.

## Workspace

After sign-in, Workspace is home. The left strip leads to Overview, Workspace, Wiki and Settings.

- Click an agent or file to open it in a tab, or to go to its tab if it is already open. The + menu offers the five most recent items and global search. Use the space dropdown to switch spaces.
- Expand an agent with its caret to see up to five recent conversations. **Show more** reveals older threads; **Show less** returns to the latest five. Use the three-dot menu to start a chat or edit the agent.
- Drop files on a chat, paste an image, or use the paperclip to send files of any type with a message. The agent finds them in `/workspace/attachments`.
- Choose **View plan** to open a `.plan` file beside the chat or in a tab when space is tight. Inspect a node for dependencies, files and agent chat. Raw shows the entire Markdown document, including the `polvo:flow` YAML block and Mermaid diagram.
- Drag chats, files and agents into a pane or Shift-click to split. Drag tabs to reorder. Drag a split pane's header to an edge to move it, the middle to swap, or the tab bar to detach it.
- Use the tab actions menu or right-click a tab to group, rename or split. Drag a divider or the edge of a sidebar to resize; double-click to reset.
- On a phone, swipe right to open the menu, and in from the right edge to open Files. Swipe back to close.
- Search with Cmd/Ctrl+K. Edit Markdown as a document or as text, and save with Cmd/Ctrl+S.

The Wiki page shows the notes and a graph of their links. Click a dot to open its note beside it.

- Under Settings → Agents, customize a silhouette or upload an avatar, edit `SOUL.md` visually or as Markdown, and assign skills and services.
- **Space access** shares an agent’s identity and personality with selected spaces, not chats, models, skills or credentials. Every space has one main agent. Choose **Set as main** on a replacement before removing the current one.
- Credentials holds device-wide provider accounts and space-local service access. Switching harnesses shows a handoff warning.

## Server development

The Rust server (`polvo`) runs on loopback (`127.0.0.1:4141`) with SQLite persistence, owner password / bearer auth, resumable per-space SSE replay, and a Sandcrab/Docker live runtime by default, plus a deterministic offline runtime (`--runtime scripted`). `npm run dev` serves the same React app and still needs the Polvo server for sign-in and workspace data.

- **Dev pair:** `npm run dev:all` starts `polvo serve --dev` on `http://127.0.0.1:4141` alongside the Vite dev server on `http://localhost:3000` (with `/api` proxied). Pass extra server flags after `--`, e.g. `npm run dev:all -- --dev-space demo --project /path/to/proj --readonly /path/to/ro`. Repeat `--dev-space`, `--project`, and `--readonly` (matched by index) to register a second dev space for isolation tests.
- **Production build:** `npm run build && cargo build --release -p polvo && ./target/release/polvo` builds and embeds `apps/web/dist` directly into the `polvo` binary (no production Node service).
- **Release package:** `./scripts/package.sh` writes a host tarball under `dist/release/`. CI builds Linux x86_64 and macOS Apple Silicon artifacts; see [docs/release.md](docs/release.md).
- **Verification:** `./scripts/check.sh` runs the checks (`npm ci`, `npm run build`, `cargo fmt`, `cargo clippy`, `cargo test -p polvo`, `npm run test:unit`, `npm run test:e2e`, plus absence checks for `polvo-bot`, `host-sandbox`, and `sandcrab-guest`).
- **Optional sibling override:** See [docs/dev/sandcrab-override.md](docs/dev/sandcrab-override.md).

## Implementation handoff

Start with the [install guide](docs/install.md) or [local runbook](docs/dev/local.md), then the [docs index](docs/README.md). The plans and evidence from the first build are in [docs/archive/initial-build](docs/archive/initial-build/) as history. Sandcrab is the pinned Rust dependency; `polvo-bot` is for study only. Vendor ACP adapters are wired, and real Claude or Antigravity turns still need the pinned guest binaries installed.

## Prototype provenance
The React prototype lives in `apps/web/src`. Its `character/` sources and favicon use the silhouette engine from `polvo-bot` v0.5.5 (`f20aedb0`), plus the crab shape from `feat/crab-character` (`1ef049d9`) and UI tokens from `a78809d5` (AGPL-3.0-only; see [license](apps/web/src/character/LICENSE)). Imports were adapted for local use.

The repository still has no root `LICENSE` file. Confirm v2 licensing, retention of AGPL-adapted assets, and vendor redistribution terms before public distribution. See [docs/archive/initial-build/evidence/phase-1/rights.md](docs/archive/initial-build/evidence/phase-1/rights.md).
