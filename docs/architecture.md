# Architecture

Polvo is one Rust binary. It serves the React app, keeps its data in SQLite, and runs agents in sandboxes.

- `apps/server` is the Rust crate `polvo`.
- `apps/web` is the React app. A release build embeds it in the binary; a debug build reads `apps/web/dist` from disk.
- `contracts/v1/examples` holds sample JSON of the API. Tests on both sides read it. [`contracts/v1/CHANGES.md`](../contracts/v1/CHANGES.md) describes every route and event.
- `extensions/` holds the extensions that come with Polvo. The build puts them in the binary.

What the running product does, such as what an agent finds in its sandbox, is in [how Polvo works](how-it-works.md).

## Server modules

```mermaid
flowchart TD
  main --> http --> workflows --> delegation --> turns --> runtime
  http --> message_queue --> turns
  workflows --> message_queue
  http --> oauth --> storage
  runtime --> proposals --> spaces
  runtime --> wiki --> spaces
  oauth --> vendor
  runtime --> vendor --> sandbox
  wiki --> vendor
  spaces --> storage --> types
```

The diagram shows the main dependencies. An arrow means "uses". A module may also use anything lower, so `turns` calls `storage` directly.

| Module | What it does |
| --- | --- |
| `http` | Routes, login check, errors. `AppState::new` builds the app's shared services. `http/space_git.rs` serves a space to `git clone`, `git pull` and `git push` on an arm, outside the login: it checks the arm's token and starts Git's own `http-backend` with `serve_git` of `spaces/serve_git.rs`. `spaces/push.rs` takes a push, `spaces/pushed_commits.rs` decides what it may bring, and `spaces/place_files.rs` changes the files. |
| `workflows` | Runs a workflow, several steps for teammates as one unit of work, on the engine of `sandcrab-workflow`. Polvo brings the `agent_turn` step (a teammate's turn, started through `delegation`), the `action` step (an action of an extension that the space connected, never run a second time by itself: the table `started_action_steps` holds the tries that started one), the `run_workflow` tool, which runs a saved workflow (`workflows/<name>.yaml` of the space), and the one message that tells the chat that started a run how it ended. `start_from_event` starts a run for an event from outside and takes only what `approved_workflow` gives. It puts the message in the chat of its conversation first (`threads.service` and `threads.conversation`; the first message starts the chat), and the first turn for the message takes it over. The end of the run is told to nobody; a failure is also the `last_error` of the extension. An event of Polvo itself enters through `raise_event`, which saves it in `received_events` as one that may start work; from there it goes as any other. `run_schedules` does that every 30 seconds for the schedules that are due: it raises the event first and moves `next_at` after it, only if it is still the time it read. One worker, `dispatch_events`, turns the saved requests (`received_events`) into runs: it lets `receive` read them in order, drops a repeat by the event's id, checks the sender, and starts the workflows of each conversation's oldest event one after the other. It checks the sender again just before a start. A request stays while `receive` cannot run, as when the sandbox does not start. It must be the only worker on a data folder. `event_runs` says which it started: a restart starts none twice, and the limit per hour counts them. An event that is done keeps only its ids, for two days. That an event started a run is in the run's `origin`, `event:<chat>` where a chat's own run has `<chat>`: it is saved with the run, before its first step starts. The engine keeps its runs in two tables of its own in Polvo's database, through its own connection. Polvo's transactions take the write lock when they start, so the two wait for each other. For a workflow that the owner turned on for an event, `approved_workflow` gives its content only while the file has the SHA-256 that the owner approved. |
| `delegation` | Starts a teammate's turn in a new chat for the `delegate_task` tool, and brings its result back to the chat that asked. The task and the result are `teammate` messages, from the chat that sent them; a result also says how the turn ended. A delegation is a run with a parent: no table of its own. A space runs at most five teammates' turns at once, whether `delegate_task` or a workflow step gave them: a delegation over the limit is refused, a step waits. At most two of the five are about something from outside, and a space has at most two runs of events at once. |
| `message_queue` | What the owner sends to a busy chat waits in the table `queued_messages`, and goes to the agent as one message: into the running turn when the agent takes it there (see `turns`), else when the chat is free: at the end of a turn, when the server starts, or at once when the owner asks. |
| `turns` | Runs one agent turn: starts the runtime, saves its events and reports the end. When the last open tool call of a batch ends, it offers what waits in the chat to the running agent (`Runtime::steer`). The messages stay in `queued_messages`, marked in memory so that nobody can take them out, until the agent has them; then one transaction makes them a `user` message of the run. A turn whose last reply is for somebody else is offered nothing, or they would get the answer to the owner: a delegated task, a step of a workflow, a message from outside. Nor is a queue that waits for the owner after a stop or a failure, or a command such as `/compact`, which Claude Code runs only after the turn. |
| `runtime` | Talks to the agent in its sandbox. Holds the Polvo tools: `wiki_search`, `create_agent`, `delegate_task`, `run_workflow`, `run_action`, `open_workbench` and `remove_workbench`. A tool runs on a thread that may block, and gets the signal of its turn: `run_action` waits for its action there, and stops it when the turn is cancelled or over; the turn ends when the action is gone. The calls of one turn run side by side. A turn in which an action ran is not tried again by `FallbackRuntime`. When a turn ended before the agent got its message, as when the sandbox did not start, the next turn of the chat brings that message (`missed_messages.rs`). |
| `oauth` | Sign-in to model providers. `claude_token` gives the access token of the Claude Code sign-in to a turn that has its own Claude folder, and renews it first when it is about to end. |
| `proposals` | Saves what an agent changed in its own files, or asks the owner first. |
| `wiki` | Search of wiki notes (full-text, and qmd in a sandbox), links and renames. |
| `spaces` | The space on disk: `space.yaml`, agents, skills, projects, tasks, Git. |
| `chat_folders` | The folders of one chat in the data folder: its `/tmp`, its own Claude folder if it has a message from outside, the files that the owner attached, and the pictures that its tools returned. |
| `extensions` | Reads an extension, a folder in `extensions/` of the data folder with an `extension.yaml`, and runs one of its actions: a program that gets JSON on stdin and answers with JSON, in a sandbox of its own that holds the extension's folder and nothing of a space. One minute and 1 MiB of output; its secrets are masked in what it prints. At most two actions run at once in the server, and the others wait. `run_action` returns when the program and the sandbox are gone, also when it is told to stop, and tells its caller when the program starts. A space connects an extension with the fields of the manifest: `extensions` checks what the owner sent against it, and `storage` keeps a row per space and extension in `extension_connections`, the secrets encrypted. A space can also save the fields in steps before it connects, so that a service can check the webhook address first: such a row is not `connected`, and nothing but that check can use it. A change reads, merges and writes in one transaction of `storage`, so that no other change and no removal comes between. `extensions` is the one place that decrypts a connection, for `http`, for the `action` step and for the `run_action` tool. `connection_for` is the one rule for who runs an action for a space: the extension is connected, the connection is readable and has every credential of the manifest, and the extension has the action. `write_built_in` writes the extensions that come with Polvo (`extensions/` of the repository, built into the binary) into the data folder at each start, whole: such a folder is Polvo's. One of them, `polvo`, only declares Polvo's own events: a trigger on `spaces` gives every space its connection, so the rules, the approvals and the status of these events are rows like any other's. See [the format](extensions.md) and [the plan](plans/extensions.md). |
| `arms` | The owner's other computers, which join this hub to lend it compute. `JoinCodes` holds the one-time codes that the owner made, in memory only. `ConnectedArms` holds the open connection of each arm, also in memory: an arm is online while it is there. The HTTP routes, the runtime and its tools share the one of `CrabRuntimeServices`. It takes only an arm of the hub's own version, and remembers in memory which it refused, so they show as needing an update. `run_arm` is all that `polvo arm` runs on the other computer: it trades a code for a token, keeps the token with the hub's address in a folder of its own, without a database or an HTTP server, and stays connected by a WebSocket, which it opens again after every end that another try can change. Before that it starts Sandcrab's server inside itself (`arms/sandcrab.rs`), whose settings are all that limits a hub there. The hub reaches it with `ConnectedArms::ask_sandcrab`: one call of Sandcrab's own client over one stream, a WebSocket that the arm dials for it. `open_stream` on the hub and `carry` on the arm are the two ends, and only they know how the bytes travel. A workbench is a named sandbox that a space has on an arm (`arms/workbenches.rs`). The hub keeps no list of them: it labels each with its space, its name and the agent that opened it, asks the arm for those labels, and checks them again in the answer. Opening and removing go on when the tool stops waiting, and hold the name until they end, because an arm lists a sandbox only when it is ready. Of two with one name it always takes the oldest. Every open also lets `ssh` in and repairs what is missing for it: `ssh_folder.rs` writes the key, the host key and the config into `~/.ssh` of the space's home, and follows no link there, since agents write in it; `ssh.rs` puts the public half into the workbench. `carry_ssh` then carries one connection of `ssh` to an `sshd` that it starts for it. `arms/update.rs` puts a newer Polvo in the place of the arm's own program when the hub's refusal says that the owner wants that: it runs the root `install.sh`, which is compiled in, into a folder beside the program, then renames. The wish of the owner is a state of the refused arm in `ConnectedArms`, so it has no table. `answer_git` is `polvo arm git-credential`, which gives the token to the computer's own Git, for the hub's address only. The hub keeps an arm as a row with the hash of its token and when it was last heard. |
| `storage` | The SQLite database and the encrypted secrets. |
| `auth` | Owner login. |
| `vendor` | The install of `gh` and the vendor command-line tools. |
| `sandbox` | Starts every sandbox, with Sandcrab on Docker. One for a turn is tried once more when it does not start; one for Polvo's own jobs, such as an action or an install, is not. |
| `events` | `EventStreams` sends events to the open pages. |
| `types` | Ids, states, API bodies and stored records. No logic. |
| `config` | Every setting: flags, environment variables and the `.env` file. |

## The dependency rule

A module uses only the modules after it in this list:

`http workflows delegation message_queue turns runtime oauth proposals wiki spaces chat_folders extensions arms storage auth vendor sandbox events types config`

`scripts/check.sh` holds the same list, and fails on a dependency that goes the other way or on a module that the list lacks. If a lower module must call a higher one, pass a function in. `workflows::TURN_HOOKS` is the example: `turns` and `runtime` call it without knowing `workflows` or `delegation`.

## The sandbox of a turn

`TurnEnvironment` in `runtime/crab/environment.rs` holds what a turn gets: folders, variables, network and accounts. `prepare_turn` fills it, and `sandbox_spawner` starts the sandbox from it. Crab, Claude Code and Antigravity all use both. Two ports of the host's side can be in it: the one of the tools, and `answered_port` (`SSH_PORT` of `arms`), which leads to the workbenches of the turn's space and is there only when the hub has an arm: `ssh` in the sandbox connects there through `arms/polvo_ssh.py`, its `ProxyCommand`. Nothing listens on the host for the second: the code that answers it is handed down with it, and knows the space and the chat from the turn (`ssh_port` in `runtime/workbench_tools.rs`). A sandbox can mount the folders of its turn and nothing else of the host. A project has its real path there.

Projects never nest. A project is never inside another project or a space, and never holds one; two spaces can attach the same folder. So no agent can write the parent of a folder that a sandbox mounts, or the Git config of a space. Polvo refuses such an attach. A turn leaves out a nested project that an older version attached, and Polvo refuses a space that overlaps a project.

The sandbox is the boundary. Inside it the agent has the secrets of its accounts as variables. The prompt names the variables, never their values.

Agents can write a project's `.git/config` and put repositories in the wiki, and Git runs programs that a config names. So on the host, run Git only through `git_run`, `run_git` and `git_each` in `spaces/git.rs`, and `serve_git` in `spaces/serve_git.rs`. They turn off hooks, the file system monitor and commit signing. Filters still run, so the owner's git-lfs works. So in a project, never run a command that reads the working files, such as `git status`.

`serve_git` answers a clone, a pull or a push from another computer. So it also leaves out the Git config and the variables of the user who runs Polvo, offers only `main`, and holds Git to version 0 of its protocol: in version 2 Git gives out every commit whose id it is asked for, also one of a hidden branch. Version 0 does not check every id either, so before Git packs, `PACK_ONLY_MAIN` refuses the request unless every wanted id is a commit of `main`.

A push from an arm (`take_push` in `spaces/push.rs`) goes first to a trial, a repository without files in `pushes/` of the data folder that borrows the commits of the space: Git checks the objects there, and Polvo reads what the commits bring. No lock is held until then. So a refusal comes before a file changes, and no hook is needed. The list of what only the hub changes is `only_the_hub_changes`. Then, under the lock of the agents' files and the lock of the commits:

1. The space takes the commits, and Git writes the changed files and a new index into a folder in `.git/polvo-push`. This is the slow part, and the one that fills a disk.
2. The space is checked: nothing uncommitted is in the way, and no Git is at work.
3. `place_files` renames the files into place, and deletes what the push deletes. A file with a new name is placed before the old one goes, so that it is never missing. A running agent writes without the locks, so no look before a rename is late enough: the new file and the old one change places in one step, and what came out is compared with what was there at the check, by content. If it is something else, it goes back and the push stops there.
4. The new index is renamed into place, and `main` moves.

A stop of the hub at any moment leaves each file as it was or as pushed. Files that were placed before `main` moved are an uncommitted change, which the next commit takes. Nothing has to be repaired at the start: the next push empties `.git/polvo-push` before anything else, also when it brings nothing.

One text can be lost so: what an agent saved in the instant of the swap, when the hub is stopped before it goes back. It is then in `.git/polvo-push/<folder>/files/<path>`, or in `.git/polvo-push/<folder>/deleted` when the push deletes the file, and the next push removes it. Polvo does not look for it: that folder can also hold a file that Git had only half written, which looks the same.

Some disks, such as a network share, cannot swap two files. There a look right before the rename has to do, and the log has one warning for each push that changes a file.

The tasks are compared with their last rows twice, just before step 2 and just after step 4: what an agent moved until then stays the agent's, and what the push moved is the owner's, whoever the commits name as their author.

The client chose everything in a push, so `spaces/pushed_commits.rs` trusts none of it. A few folders that repeat one another stand for any number of paths: before anything else it counts what each commit holds and how many others it joins, and it reads Git's output with `git_each`, which holds one path at a time. Git also takes a commit that names something the hub has and the client never sent, such as a commit of a hidden branch, and a fetch would then give it out. So everything that the new commits need must be in the upload or on `main` already.

Two things are never done: a file that a `.gitignore` names is not written over (one that is already as pushed is no obstacle, because a push that was cut off can have placed it), and a folder such as `tasks/` stays when its last file goes, because a sandbox has it mounted. What an agent writes during a push can still be lost in these cases:

- A program opened the file before the rename and writes to it after the comparison, without opening it again. A save that empties or replaces the file is found.
- The hub is stopped in the instant between finding a change and putting it back, or the file is written several more times in that instant.
- The disk cannot exchange two files, as some network shares. Then the look right before the rename is all there is.

While an agent writes, each push finds something new to commit, so a pull is soon old. `git pull --rebase && git push` as one line leaves the least time between the two.

Polvo's own tools run on the host. Crab calls them directly. Claude Code and Antigravity reach them through a port of the sandbox that Polvo forwards to `ToolsBridge`.

Every harness reports text, tools and usage through `TurnOutput` in `runtime/turn_output.rs`. Claude Code and Antigravity speak ACP, read in `runtime/acp/client.rs`. A message for a running turn of Claude Code goes with `_session/steering`. Its answer `injected` only says that the message waits in Claude Code; the message counts as taken when Claude Code repeats its text in a `user` message, just before the model gets it. The text must be ours, apart from white space around it. Without it, as after a stop, a failure or a crash, the message goes on waiting in Polvo. Antigravity does not know the method, so it is not asked (`Runtime::can_steer`): its messages go at the end of the turn. For Crab, `runtime/crab/session.rs` gives the message to Sandcrab (`EngineHandle::steer`), which takes it after the running tool calls, or after an answer that would have ended the turn, and says whether it did. The usage of a turn over ACP comes with its result; when a turn of Claude Code ends without one, Polvo records what its replies had reported until then. A picture that a tool returns is kept in `tool-images/<chat>` of the data folder (`chat_folders.rs`), and its event only names it. Polvo allows every permission they ask for.

The limits of a subscription are kept with its account, in `metadata_json`. Claude Code reports them during a turn. OpenCode Go and Antigravity are asked after one, at most every five minutes, in `runtime/limits.rs`; the turn does not wait for the answer, and a failure keeps the last reading. A new reading replaces only the limits it names, because Claude Code names those of the model in use.

## The event stream

Each tab of the web app has one event stream, for the space on screen. `openSpaceStream` in `api/stream.ts` opens it, and opens it again a second after a failure. The server sends only what happens while a stream is open. So the page loads its data after the stream opens, and again each time it opens:

- A chat holds events until its snapshot arrives, then applies those with a higher cursor. The snapshot has the last 10 messages with their runs and tool calls; the page asks for the 10 before them when the reader reaches the top (`?before=`). When the stream opens again, it asks for all from the oldest message it shows (`?from=`), so nothing it has goes away.
- Every other part uses `useSpaceData`: it loads once, and again after the events it names. Nothing asks the server on a timer.

`insert_event_tx` in `storage/sqlite/mod.rs` gives each event its cursor. It saves only the events that a thread snapshot reads. `tasks.changed` has no data and no cursor: `record_task_changes` sends it once the new rows are there. `arms.changed` belongs to no space, so `publish_to_all` sends it to the open streams of each.

Each open stream watches the folders of its space and projects (`spaces/watch.rs`) and sends `files.changed` at most twice a second. It watches only the folders that the Files tab shows, each on its own, so it never enters `target` or `node_modules`; a folder made later is watched from then on. Each folder is watched before it is read, so one made meanwhile is not missed. When the system allows no more watches, it warns once and watches what it has. The stream opens before the watch is ready, which takes a moment and longer with many folders on a slow disk; a change before that is not reported. It follows no links and ignores reads. The page then lists the files again and reads the open ones. When a project is attached or detached, storage sends `projects.changed`: each stream then watches the new folders and sends `files.changed` once when it does, for what changed in between, and the page loads the space again. When an agent creates another with `create_agent`, it sends `agents.changed`, and the page loads the space again too. When a workflow run or one of its steps changes its state, `workflows` sends `workflows.changed`, and the chat loads the cards of its runs again. If watching fails, the log says so and the stream stays open. On Linux the system limits how many folders can be watched.

The server ends the stream of a page that falls behind, and all streams when it stops.

## The web app

`apps/web/src` has six folders:

| Folder | What it holds |
| --- | --- |
| `api/` | The calls to the server (`client.ts` and the `*Client.ts` files), the event stream, and the state of a chat (`reducer.ts`, `useThread.ts`). |
| `app/` | The frame: sign-in, the left strip, the sidebars, the pages and the phone layout. |
| `domains/<subject>/` | One folder for each subject, such as `chat`, `tasks`, `wiki` or `settings`. |
| `ui/` | Our own controls: `Button`, `Input`, `Dialog`, `Menu`, `SearchSelect`, `Switch`. Use these, never a raw native control. |
| `shared/` | Parts that several subjects use, such as the Markdown editor, code blocks and avatars. |
| `character/` | How an agent is drawn. |

## Where things go

| You add | Put it in |
| --- | --- |
| An id or a state | `types/ids.rs` or `types/states.rs`. Text becomes the type where it enters the server. |
| A request or response body | `types/` |
| SQL | `storage/sqlite/`, in the file of its subject. Only the wiki search index, a separate file, has its own in `wiki/index.rs`. |
| A check or change of files in a space | `spaces/` |
| Something every agent finds in its sandbox | `runtime/crab/environment.rs` |
| Something that happens before, during or after a turn | `turns.rs` |
| A setting | `config.rs` |
| Setup at startup | `main.rs` |
| A part of the page that shows live data | A hook with `useSpaceData`, as in `domains/overview/useSpaceUsage.ts` |
| A part of the page | `apps/web/src/domains/<subject>/` |
| A button, input or other control | `apps/web/src/ui/` |

Storage is synchronous. It has one connection that writes and one that only reads, so a read does not wait for a commit; all writes go through the first. The workflow engine writes its own two tables through a connection of its own. A commit does not wait for the disk (`synchronous = NORMAL`): a crash of Polvo loses nothing, a power cut can lose the last seconds. In a handler or task, short queries may run in place. Run Git, file walks and other slow work off the async threads: `helpers::blocking` in handlers, `spawn_blocking` elsewhere.

## Add an endpoint

1. Put the request and response types in `types/`.
2. Write the handler in `http/<subject>.rs`. Take `space: Space` to get a valid space and its folder. Return `ApiResult<T>`, with errors from `ApiError`.
3. Add the route in `build_router` in `http/mod.rs`. Routes there need a login.
4. Describe it in `contracts/v1/CHANGES.md`. If the web app uses it, add an example and the client call in `apps/web/src/api/`.
5. Test it with `Fixture::http` in `apps/server/tests/`.

## Add a tool

First ask if a file can do it. A tool makes something happen now; anything else is a file the agent edits.

1. Write a function that returns a `Tool`: name, description, input schema and handler together. `wiki_search` in `runtime/tools.rs` is an example.
2. Add it to `tools()` in the same file.
3. Add its name to the list in `tests/polvo_tools.rs`. The test calls each tool with input made from its own schema, and fails if one is missing.

## Add a migration

Add one file, `apps/server/migrations/sqlite/<UTC YYYYMMDDHHMM>_<what_it_does>.sql`. The build finds it. Never edit or rename one that was merged. The full rules are in [local development](dev/local.md#adding-a-migration).

## Add a test

- A plain function: a unit test in the same file.
- Behaviour a user or agent can see: `apps/server/tests/<behaviour>.rs`, with `Fixture` from `tests/support`. It runs a real server with scripted replies and a temporary folder.
- Web logic: `<file>.test.ts` beside the code.
- A whole flow in the browser: `apps/web/e2e/`.

Name tests after the behaviour. While you work, run the ones your change can break. GitHub runs them all on each pull request.
