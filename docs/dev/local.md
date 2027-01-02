# Local development and testing

How to run Polvo from source and test a change. What the running product does with sandboxes, files and accounts is in [how Polvo works](../how-it-works.md). Where code goes is in [architecture](../architecture.md).

## What you can run

| Mode | Command | Use it for |
| --- | --- | --- |
| Scripted server | `cargo run -p polvo -- --runtime scripted --port 4141` | Sign-in, spaces, files, delegation, proposals, wiki, Overview against deterministic replies |
| Live Crab | `cargo run -p polvo` | Real sandbox turns with Docker, `crabd`, and a configured model account |

To serve the built web app from the server, as a release does:

```sh
npm run build
cargo run -p polvo
```

That starts the live server on [http://127.0.0.1:4141](http://127.0.0.1:4141) and opens the browser. The server prints a link with a pairing code after `#` and opens it. Choose a password, then follow the first run: a space, the main agent, a model and a project, each skippable after the space. Later starts print no code: sign in with the password.

`--runtime` defaults to `live` and can be omitted. `polvo serve` still works. Pass `--no-open` to skip launching a browser.

While you change the web app, run the pair:

```sh
npm run dev:all
```

It starts the server with `--dev` and scripted replies on port 4141, and Vite on [http://localhost:3000](http://localhost:3000), which reloads the page on each edit and passes `/api` to the server. Open that address; the first time, enter the pairing code that the terminal prints. Flags after `--` go to the server, such as `npm run dev:all -- --data-dir /tmp/polvo-dev`. `POLVO_RUNTIME=live` gives real turns. `npm run dev` alone serves the page without a server, and the page then asks you to start one.

Every setting of the server is in `apps/server/src/config.rs`, and `cargo run -p polvo -- --help` lists them. Add a new one there, never read the environment elsewhere.

## Prerequisites

- Node 22.12+ and a current stable Rust toolchain
- For live Crab: Docker, the Sandcrab `crabd` binary, and the `sandcrab/general:0.1.0` template. Step 4 of [Run on a VPS](../install.md#run-on-a-vps) has the two commands that install [Sandcrab](https://github.com/polvera-org/sandcrab) and build the template.
- A model account in Settings → Credentials, or `SUBQ_API_KEY` in the environment
- Optional wiki semantic search: install it from Settings › Space › Wiki search. Full-text search works without it.

`crabd` is detected from `SANDCRAB_CRABD`, `$SANDCRAB_HOME/dist/current/crabd` or `~/.sandcrab/dist/current/crabd`, in this order. Template directories default to `$SANDCRAB_HOME` or `~/.sandcrab`. Every sandbox runs on Docker.

Data lives outside the Git space, in the platform Polvo data directory unless you pass `--data-dir`. Spaces themselves are ordinary local Git repositories.

## First local journey

1. Start the live or scripted server and sign in.
2. Create a space. Polvo is the only agent.
3. Attach a project folder from Settings if you want the agent to edit real files.
4. Chat in Workspace. Direct file edits save immediately. Identity changes to `SOUL.md` or `agent.yaml` appear as proposal cards.
5. Ask Polvo to plan bigger work. A live agent starts at once. The scripted server first asks for the outcome, unless you say `just do it`. A line `delegate to <agent id>: <task>` in a message makes the scripted agent give that task to a teammate, as a live agent does with `delegate_task`.
6. A delegation shows as a card in the chat: one row for each teammate, with **Open chat**. A task's `plan.md` draws its steps as a graph; nothing runs it.
7. Open Overview to see what waits for you, what each agent does, the tasks done and the agent work of the last 14 days, what this month costs, and how much of each subscription is used.

Once the browser is signed in to a live or scripted server, Overview and Workspace use that space’s real records.

## The system prompt

The text of the system prompt is in `apps/server/prompts/`, one Markdown file for each part, and every harness gets it. `apps/server/src/runtime/prompt.rs` picks the parts for a turn and fills in each `{{name}}`. A line whose value is empty is left out, and so is a part where all values are. The files are built into the server, so build it again after an edit.

A part that changes between the turns of a chat goes into `PreparedSpaceTurn::context` instead, the `<context>` block of the message (`prompts/context.md`). [What an agent is told](../how-it-works.md#what-an-agent-is-told) says why.

## Adding a migration

Print the timestamp, in UTC:

```sh
date -u +%Y%m%d%H%M
```

Add one file, `apps/server/migrations/sqlite/<timestamp>_<what_it_does>.sql`, for example `202701311530_add_thread_labels.sql`. The build finds it, and fails if the name does not match the pattern. Polvo applies it the next time it opens a database.

- Name the file after what changes, never after a plan step or an issue.
- Do not edit or rename a migration after it is merged. Databases record it by name, so a renamed file runs again. Add a new migration instead.
- Do not write `BEGIN` or `COMMIT`. Polvo runs each migration in its own transaction, and a failed one is rolled back and retried on the next open.
- A migration merged late also runs on databases that already have newer ones. If it touches the same table as a newer one, give your file a new timestamp before you merge it.

## Verification

```sh
./scripts/check.sh --skip-install
```

GitHub runs this on each pull request, its three parts side by side: `fast`, `rust` and `e2e`. `./scripts/check.sh rust` runs one of them. Before you push, the quick checks and the tests that your change can break are enough. In an agent's sandbox the full run takes far longer than on GitHub.

`fast` checks the names and the direction of the server's dependencies, Rust formatting and clippy, and runs the unit tests of the web app. `rust` is `cargo test -p polvo`. `e2e` builds the web app and the server, and runs Playwright. To run less than a part:

```sh
cargo fmt --all -- --check
cargo clippy -p polvo --all-targets -- -D warnings
npx tsc --noEmit && npx tsc -p tsconfig.node.json
cargo test -p polvo --test tasks            # one file of apps/server/tests
npx vitest run apps/web/src/api             # the unit tests of one folder
npm run build && cargo build -p polvo       # the e2e tests start target/debug/polvo, which serves this build of the page
npx playwright test apps/web/e2e/tasks-page.spec.ts
```

Each e2e file starts its own scripted server, on its own port and a temporary data folder (`startPolvo` in `apps/web/e2e/polvo.ts`). The e2e tests need two browsers, Chromium and WebKit (for the phone screen): install them once with `npx playwright install --with-deps chromium webkit`. Server tests that replace Claude Code or Antigravity use `apps/server/tests/fixtures/fake_acp.py`, through `POLVO_ACP_COMMAND`.

Live Docker tests are ignored. These need Docker, `crabd` and the network, but no account. GitHub runs them every night ([`live-docker.yml`](../../.github/workflows/live-docker.yml)), on Linux with the Sandcrab release that `Cargo.toml` pins:

```sh
cargo test -p polvo --lib sandbox -- --ignored
cargo test -p polvo --test turn_environment -- --ignored
cargo test -p polvo --test live_extension_actions -- --ignored --nocapture
cargo test -p polvo --test live_arm_sandbox -- --ignored --nocapture
cargo test -p polvo --test live_workbench_ssh -- --ignored --nocapture  # as the user with id 1000
cargo test -p polvo --test sandbox_boundaries_live -- --ignored --nocapture --skip probe_provider
```

No pull request waits for them. See how the last nights went, or run them on a branch that changes sandboxes:

```sh
gh run list --workflow live-docker.yml --limit 5
gh workflow run live-docker.yml --ref <branch>
```

The rest needs a person with an account. These four need a SubQ key. They write a file and resume the chat, try to change a read-only folder, stop a turn, and kill its sandbox:

```sh
SUBQ_API_KEY=... cargo test -p polvo --test live_runtime_docker -- --ignored --nocapture
```

These two need one too. Two teammates at once change one project in worktrees and merge them, and a simple chat makes no worktree:

```sh
SUBQ_API_KEY=... cargo test -p polvo --test live_worktrees -- --ignored --nocapture
```

These two need more accounts. An agent clones a repository, runs its tests, pushes a branch and opens a pull request, once with Crab and once with Claude Code. The test prints the pull request, closes it and deletes the branch:

```sh
export POLVO_LIVE_REPO=owner/name         # a small private repository with tests
export POLVO_LIVE_GITHUB_TOKEN=...        # may push and open pull requests there
export SUBQ_API_KEY=...                   # for Crab
export POLVO_LIVE_CLAUDE_LOGIN=...        # <data directory>/oauth/claude, after a sign-in in Settings
cargo test -p polvo --test live_pull_request -- --ignored --nocapture
```

Release packaging and the CI workflows (Linux only) are documented in [install.md](../install.md) and [release.md](../release.md).
