# Local development and testing

This is the current developer guide for running Polvo v2 on one machine. The build plans and probe reports under `docs/archive/` are history.

## What you can run

| Mode | Command | Use it for |
| --- | --- | --- |
| Scripted server | `cargo run -p polvo -- --runtime scripted --port 4141` | Sign-in, spaces, files, delegation, proposals, wiki, Overview against deterministic replies |
| Live Crab | `cargo run -p polvo` | Real sandbox turns with Docker, `crabd`, and a configured model account |

`npm run dev` still serves the React app, but without the Polvo server the page asks you to start the backend. The Atlas Studio demo is no longer a production fallback.

The production-shaped start command is:

```sh
npm run build
cargo run -p polvo
```

That starts the live server on [http://127.0.0.1:4141](http://127.0.0.1:4141) and opens the browser. The server prints a link with a pairing code after `#` and opens it. Choose a password, then follow the first run: a space, the main agent, a model and a project, each skippable after the space. Later starts print no code: sign in with the password.

`--runtime` defaults to `live` and can be omitted. `polvo serve` still works. Pass `--no-open` to skip launching a browser.

## Prerequisites

- Node 22.12+ and a current stable Rust toolchain
- For live Crab: Docker, the Sandcrab `crabd` binary, and the `sandcrab/general:0.1.0` template
- A model account in Settings → Credentials, or `SUBQ_API_KEY` in the environment
- Optional wiki semantic search: install it from Settings › Space › Wiki search. Full-text search works without it.

`crabd` is detected from `SANDCRAB_CRABD` or `~/.sandcrab/dist/current/crabd`. Template directories default to `$SANDCRAB_HOME` or `~/.sandcrab`. Every sandbox runs on Docker.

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

Its text is in `apps/server/prompts/`, one Markdown file for each part, and every harness gets it. `apps/server/src/runtime/prompt.rs` picks the parts for a turn and fills in each `{{name}}`. A line whose value is empty is left out, and so is a part where all values are. The files are built into the server, so build it again after an edit.

## Harnesses

Each agent has a `harness` field in `agents/<id>/agent.yaml`:

- `crab` (default): built-in Crab through Sandcrab
- `claude`: Claude Code ACP adapter in the guest
- `antigravity`: `agy acp` in the guest

Settings → Agents has one searchable Model list across every configured harness. Choosing a Claude or Antigravity model selects that harness. You can add up to two fallback models. If a limit is hit, or the current model fails three times after exponential backoff, Polvo continues with the next fallback. The same primary picker is in the chat composer. Switching harness warns that later turns continue from a summary.

Vendor harnesses run only inside the sandbox. On the first Claude Code or Antigravity turn, and again after a pinned version changes, Polvo installs the pinned Linux payloads into the local data directory and mounts them at `/opt/polvo`. Coding-agent sign-in now uses those Linux CLIs so the sandbox can reuse the isolated login. macOS keychain logins from earlier host-only sign-in are not enough for a guest turn; sign in again from Settings if a vendor turn reports a missing sandbox login. The install and the login each run in a container named `polvo-install-…` or `polvo-login-…`. Polvo removes it when the sign-in fails, when the 10-minute install limit or the 15-minute sign-in limit hits, or when the owner leaves the sign-in sheet.

Vendor turns also get Polvo's tools for wiki search, specialist creation and delegation, as an MCP server. Its access ends with the run. A vendor's own subagents are not Polvo teammates.

Pinned versions:

- Claude adapter `@agentclientprotocol/claude-agent-acp` `0.119.2` with CLI `2.1.356`
- Antigravity CLI `1.6.1` via `agy acp --gemini-dir /auth/antigravity`

The Claude adapter runs on the Node of the `general` image. When you change its version, check that it still passes on the `user` messages with the origin `human`, and that they repeat a steered text as `Offered` in `runtime/acp/client.rs` expects: else a message that Claude Code took in the middle of a turn is sent again at the end.

ACP protocol tests use `apps/server/tests/fixtures/fake_acp.py`. Set `POLVO_ACP_COMMAND` only for local fake-process experiments. Every setting of the server is in `apps/server/src/config.rs`: add a new one there, never read the environment elsewhere.

## The sandbox of an agent

Every harness gets the same sandbox: the `general` image, 4 GB of memory, the projects, the wiki and the agent's own files.

- **Home.** `/home/sandcrab` is `homes/<space id>` in the data directory. All agents of a space share it, and it stays between turns. `npm install -g` installs there. `~/.local/bin` and `~/.cargo/bin` are on PATH, so tools that agents install, such as Rust with rustup, are there in later turns. Polvo writes a `.gitconfig` with your global Git name and email if the home has none.
- **/tmp.** Each chat has its own, `tmp/<thread id>` in the data directory. It stays between turns, and Polvo removes it 5 minutes after the last turn of the chat ended. If a project of the agent is inside `/tmp`, `/tmp` is new in every turn instead.
- **Attached files.** What you attach to a chat is in `attachments/<thread id>` in the data directory. The agent reads it in `/workspace/attachments` and cannot change it. Polvo keeps these files.
- **Everything else** in the sandbox is gone after the turn.
- **Network.** It is on. Turn it off for a space in Settings → Space, or with `network: false` in `space.yaml`. Claude Code and Antigravity then fail at once, because they cannot reach their model.
- **Git and gh.** With a Git account in Settings → Space, both are signed in to its host and to no other. The token is in `GH_TOKEN`, or in `GH_ENTERPRISE_TOKEN` for a host other than github.com. SSH remotes of that host use HTTPS. Polvo installs the pinned `gh` in `tools/` of the data directory in the background, when the first sandbox starts. Turns do not wait for it. If that fails, the log says so and the next turn tries again.
- **Service credentials.** Each one assigned to the agent is a variable named after its alias: `my-api` becomes `MY_API`. A name whose variable is already in use is refused.

An agent can read and send the secrets it has. Give it only accounts that you trust it with.

## Wiki

Wiki notes live in `wiki/*.md`. Search, backlinks, related notes, create-from-missing-link, and rename preview/apply are available from Workspace.

Wiki search finds notes by their words with SQLite full-text search, and by meaning with [qmd](https://github.com/tobi/qmd) once it is installed. The install puts qmd and its embedding model in `vendors` in the data directory, up to 840 MB to download and 610 MB on disk. The first search in a space starts one qmd sandbox for that space, with no network. qmd stops with Polvo, and the next start of Polvo removes its container. After a note is saved or a turn changes the wiki, qmd indexes the changed notes. A search that qmd cannot answer, because it is not installed, still starting or failing, runs full-text search, and the result says so. `cargo test -p polvo --test wiki_search_measure -- --ignored --nocapture` compares both on the notes and questions in `apps/server/tests/fixtures/wiki_search`. Rename rewrites `[[links]]` and relative Markdown links, then checkpoints the space.

## Tasks

The Tasks page shows the tasks of a space as a board or a list. A task is a folder with a file of the same name, `tasks/<name>/<name>.md`, that has its `status`, `order` and `assignee` in the frontmatter. The assignee is the id of an agent or `owner`. It says who should do the task, and starts nobody; who did it comes from the chats below. Its comments are lines of JSON in `tasks/<name>/comments.jsonl`. Other files in the folder belong to the task, and deleting the task deletes them. Every agent of the space reads and writes the same folder, and its prompt says how.

Tasks are part of the space repository, so whoever gets that repository, for example through a remote, gets the tasks and comments too. Who wrote a comment is only what the file says.

The files are the only place that says what a task is now. The database keeps what files cannot: a row in `task_changes` for each change of a status, with the run that made it, so that an open task can show the chats that moved it, and the Overview can count the tasks done each day. Polvo compares the files with the last rows when it starts, before and after each turn, after each tool call that mentions `tasks`, and before and after the owner changes a task in the app. A change belongs to a run only if that run is the only active one with the path of the task in its tool calls. So a command for all tasks at once (`tasks/*/*.md`), a change by hand and two agents at the same task link nothing. The first look at a space writes down where its tasks stand, and links nothing either.

On a Mac, Docker shares the folder over a network file system. If an agent and the owner add a comment to the same task within a few milliseconds, one of the two can be lost.

## Turns that overlap

Every turn starts right away and works in the live project and wiki folders, with or without uncommitted files. Several chats and up to five teammates' turns per space can write to the same folder at the same time. Polvo does not clone, merge or push for a turn.

A project has the same path in the sandbox as on your machine, so a Git worktree works in both. Polvo does not attach a folder that holds its data, is inside it, or has the path of a folder that the sandbox needs, such as `/usr` or `/run`. A folder on a removable drive (`/run/media/<user>/<drive>/<folder>`) can be attached; the drive itself cannot. If an agent has a project inside another of its projects, the sandbox mounts only the outer one.

The prompt names the agents that work in the same projects when the turn starts. When another agent changes code there, it tells the agent to make a worktree in `.worktrees/<task>`, merge it back and remove it. Git ignores that folder through `.git/info/exclude`. If Git refuses, for example over uncommitted changes, the worktree stays and the agent tells you.

A thread runs one turn at a time. A message sent during a turn waits on the server (the table `queued_messages`), and all that waits goes to the agent as one message: Claude Code takes it between two batches of tool calls, the others when the turn ends, with or without an open page. After a turn that was stopped or failed it waits until the owner sends it. The turn ends when its sandbox has stopped and the agent's files are saved, so it can show as running for a few seconds after the last reply.

Polvo commits to the space repository when it saves a change there, for example a file edit in the app or a new memory. Each commit holds only the changed paths. Agents edit wiki notes and tasks as files. After each turn, Polvo commits what changed in `wiki/`, `tasks/` and `workflows/`. It leaves out a Git repository inside them, because Git would run commands that its config names. A wiki search first looks whether a note was added, changed or removed, by whoever and however, and only then builds its index again.

An agent works on a copy of its own folder and its assigned skills, at `/workspace/self`. On the host that is `workcopies/<run id>-<random>/self` in the data directory, with an untouched copy in `base/`. After the turn, Polvo compares the two and saves the difference:

- Memory is saved, and merged if the file also changed elsewhere.
- A new folder in `skills/` with a `SKILL.md` joins the catalog and is assigned to the agent. An edited skill is saved to the catalog. A deleted one is only unassigned.
- `SOUL.md` and `agent.yaml` become a proposal.
- What cannot be saved becomes a draft in `agents/<id>/drafts/`. The agent gets its drafts back in the next turn.
- After a failed, cancelled or crashed turn, skill changes become drafts and deletions are ignored.

Polvo never saves links. A file over 5 MiB, or more than 20 MiB of changes in one turn, stays in the working copy. The chat shows the path, and Polvo does not delete that copy. At startup Polvo saves the copies that a crash left. It logs copies from versions without `base/` and leaves them alone.

Earlier versions gave overlapping turns a private clone in `.polvo-git-checkouts`, next to the project folder. Polvo logs each copy it finds there at startup and never merges or deletes it. Unmerged commits are on a `polvo/...` branch inside the copy. Check that branch before you delete the copy.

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

GitHub runs this on each pull request. Before you push, the quick checks and the tests that your change can break are enough. In an agent's sandbox the full run takes far longer than on GitHub.

That gate runs the web build, Rust formatting and clippy, `cargo test -p polvo`, unit tests, and Playwright e2e. The e2e tests need two browsers, Chromium and WebKit (for the phone screen): install them once with `npx playwright install --with-deps chromium webkit`. Live Docker tests are ignored. These need Docker, `crabd` and the network, but no account. Run them with:

```sh
cargo test -p polvo --lib sandbox -- --ignored
cargo test -p polvo --test turn_environment -- --ignored
cargo test -p polvo --test live_extension_actions -- --ignored --nocapture
```

These two need a SubQ key. Two teammates at once change one project in worktrees and merge them, and a simple chat makes no worktree:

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

## Known limits for this local build

- The first vendor turn downloads the Claude adapter, Claude Code, and Antigravity into the Polvo data directory. That install runs in a sandbox and needs the network.
- A sandbox holds 16 mounts. Polvo uses up to 6, so an agent can have about 10 projects.
- Overview lists the accounts billed to the space and the others that it used, removed ones too. It shows the limits of Claude Code, OpenCode Go and Antigravity as they were read after a turn in Polvo, so use elsewhere shows only after the next one. OpenCode Go and Antigravity are asked at most every five minutes, so their last turns can be missing. ChatGPT does not report its limits. Costs are what the replies said they cost, and it names the providers that do not say. Fees are the ones entered in Settings. Tasks count from the day Polvo first looked at the tasks of the space.
- Cross-space membership is stored as explicit local profile links. Sharing copies identity only. A clone never auto-links, even when agent folders match.
- A packaged macOS Apple Silicon install, restart, reconnect, and uninstall rehearsal passed on this machine. Linux release artifacts are produced by CI and were not rehearsed locally.
- A clean-machine hub journey and a live disposable-remote PAT push are still unverified.
- Remaining product decisions stay deferred to the working defaults in the initial plan: subscription fees stay attributed to one billing space, and newly created specialists persist in the space.

## Clone, backup, revoke, and recovery

A Git clone of a space carries agents, memory, skills, wiki notes, logical project references, and space history. It does not carry chats, usage, proposals, secrets, pane layouts, wiki indexes, absolute project paths, or profile links. Re-attach project folders and reconnect credentials on the new machine.

Local operational state lives in the platform Polvo data directory: SQLite, encrypted secrets, OAuth homes, the homes of the spaces, `gh` and vendor payloads, and work copies. Back that directory up if you need chats and credentials. Spaces themselves are ordinary Git repositories and can be copied independently.

Cancelling a run stops the current attempt. Durable file edits already written to a project or wiki stay. Unsaved composer drafts stay in the browser. Interrupted runs are marked interrupted on restart and need an explicit retry.

To revoke access, disconnect the provider or coding-agent login in Settings → Credentials, remove a service credential, or disconnect the Git account in Settings → Space. Later turns do not get it. A running turn keeps its variables until it ends, so also revoke a leaked secret at the provider.

A file draft keeps the revision it started from. If the file changed or was deleted since, Polvo refuses the save. Choose **Save mine** to overwrite, or take the version on disk. Drafts stay in the browser tab until you save or discard them, also if the file is gone.
