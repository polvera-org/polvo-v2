# Working on Polvo

> **When in doubt, favor the simpler, most minimal and elegant approach.**

Over-engineering is the most common way to make this codebase worse. Polvo's agent tools are the example to follow: we had 12, noticed that agents can already read and edit files, and kept 5. Deleting the rest solved the problem better than improving them.

**Minimal and elegant behind, polished and premium in front.** Both are part of "done":

- **Systems and backend:** few parts, each easy to understand. Reuse what is stored before storing more. Someone new should follow a feature from the request to the disk in one sitting.
- **Frontend:** spend the care here. It should feel calm, fast and finished: smooth motion, clear words, good empty, loading and error states, the same quality on a phone, in light and dark, and by keyboard. Typed text is never lost.
- Polish is not more features. Take things away until what stays can be excellent. When the screen needs something new from the server, add the smallest thing that serves it.

## Before you build

1. **Can we delete something instead?** Removing a feature, a layer or a special case beats adding one to manage it.
2. **Does something already do this?** Look in this repo, then in Git, SQLite, the file system and our dependencies. Extend what is there.
3. **What is the smallest change that solves today's problem?** Build that. Do not build for needs nobody has yet.

## While you build

- Add an abstraction when a second real use exists, not before. One implementation does not need a trait, a factory or a config option.
- Prefer one rule that covers every case to several rules with exceptions.
- Every new table, setting, background job, state, dependency and agent tool must be needed. If you cannot say in one sentence what breaks without it, leave it out.
- Handle failures that can really happen. For rare ones, keep the user's work safe and say what happened; do not build an elaborate recovery.
- Finish replacing things. Delete the old path, its tests and its docs in the same change.
- If a design needs pages to explain, simplify the design.

Simple does not mean careless. Never trade away the user's data, the sandbox boundary, secrets, or a test that covers real behaviour.

## Product rules

- **The sandbox is the boundary.** Inside it, the agent has the key, the network and normal tools. Do not police single commands.
- **Files first.** If it changes what something *is*, it is a file. If it makes something *happen now*, it is a tool.
- **Agents work in the real folders.** Polvo never moves work into hidden copies, and the Files tab shows what is really there.

## Code rules

- Name things after what they do, never after a plan, phase or ticket.
- Ids and states have their own types (`ThreadId`, `RunState`), never plain strings. Let the compiler catch the mistake.
- SQLite migrations are named `<UTC YYYYMMDDHHMM>_<what_it_does>.sql`. Never edit or rename one that was merged. See [docs/dev/local.md](docs/dev/local.md).
- In the web app, use our own components, never raw native controls. Check light and dark themes.
- Before you push, run the quick checks (`cargo fmt`, `cargo clippy`, `npx tsc --noEmit && npx tsc -p tsconfig.node.json`) and the tests that your change can break, not every test.
- Then open a draft pull request. GitHub runs every check there (`scripts/check.sh`, about 10 minutes on Linux). Work is done when they pass. Do not repeat the full run in a sandbox: it takes far longer there.
- A reviewer reads the code and runs only the tests for what looks risky.
- Before you open a PR that touches the web app, smoke test it in a real browser with `agent-browser` (start with `agent-browser skills get core`). Run the server on a fresh data folder with `--runtime scripted`, sign in, and click through every screen you changed: wide window and phone width, light and dark. Look for overflow, misalignment, cut-off text and native controls. Tests that pass do not catch these.

## Find your way

| You want to know | Read |
| --- | --- |
| Which modules there are, where new code goes, how to add an endpoint, a tool, a migration or a test | [docs/architecture.md](docs/architecture.md) |
| How to run Polvo from source and run one test | [docs/dev/local.md](docs/dev/local.md) |
| What the product does: spaces, sandboxes, the wiki, tasks | [docs/how-it-works.md](docs/how-it-works.md) |
| What a route or an event looks like | [contracts/v1/CHANGES.md](contracts/v1/CHANGES.md) and `contracts/v1/examples` |
| How a pull request gets merged | [CONTRIBUTING.md](CONTRIBUTING.md) |
| Everything else | [docs/README.md](docs/README.md) |

The quick checks:

```sh
cargo fmt --all -- --check
cargo clippy -p polvo --all-targets -- -D warnings
npx tsc --noEmit && npx tsc -p tsconfig.node.json
```

`docs/archive` is history. Do not follow it, and do not update it.
