# How Polvo works

What Polvo does with your files, your accounts and your computer while agents work. To install it, see [install](install.md). To work on the code, see [architecture](architecture.md) and [local development](dev/local.md).

## A space

A space is a folder and a Git repository. Polvo makes it, and you can read and edit all of it:

| Path | What it is |
| --- | --- |
| `space.yaml` | The name, the main agent, the default model and the network switch. |
| `agents/<id>/` | One agent: `agent.yaml` (model, harness, skills, projects, teammates it can delegate to), `SOUL.md` (who it is), `MEMORY.md`, `memory/` and `log/` (what it remembers, see [Memory](#memory)), `deliverables/` (files it made for you). The folder is named after the agent, and follows when you rename it. The `id` in `agent.yaml` is the folder that its chats belong to: if a rename was cut short, it still has the old one, and the next time the space opens Polvo finishes the rename and commits it. |
| `skills/<name>/SKILL.md` | A skill. An agent gets the skills that its `agent.yaml` lists. |
| `wiki/` | Notes that every agent of the space reads and writes. See [Wiki](#wiki). |
| `tasks/` | The tasks. See [Tasks](#tasks). |
| `workflows/<name>.yaml` | Saved workflows. See [workflows](workflows/README.md). |
| `projects/<id>.yaml` | The name of an attached project folder, without its path on your computer. |

A project is a folder of yours, anywhere outside the space, that you attach. Agents work in it directly. An agent works only in the projects that it has: choose them when you add a project in Settings → Space, or later in Settings → Agents. A change counts from the agent's next turn; a turn that already runs keeps the folders it started with. Removing a project from the space takes it from its agents too, and leaves the folder as it is.

Chats, usage, secrets and logins are not in the space. They are in the [data directory](install.md#data-locations).

An agent can give a task to a teammate that its `delegates` lists; the teammate works in a new chat and its result comes back. A workflow runs several such steps as one. An [extension](extensions.md) connects a service such as [Slack](slack.md).

## Hub and arms

The Polvo described here is a hub: it holds the spaces, the chats and the database at one address, and the agents' turns run on it. An arm is another computer of yours that runs the same program as `polvo arm` and joined that hub. It belongs to the hub, not to one space, and has no spaces, no login and no database of its own. A phone or a browser is not an arm.

An arm trades a one-time code from Settings → Arms for a token, keeps it with the hub's address in `hub.json`, and holds one WebSocket open to the hub, which it dials itself. The hub opens no connection to an arm. It keeps the hash of the token, and lists the arm as online while that connection is open.

Today an arm joins, shows its state and connects again by itself, and Git on it can clone every space of its hub, pull it and push to it, with the arm's token. It also runs Sandcrab's server, and the hub can open a sandbox there and run a program in it. The hub asks for a stream over the open WebSocket, the arm dials one more WebSocket for it and joins it to that server, and the arm reads none of the bytes: the settings of its server are what refuses a folder of the computer, root and a fifth sandbox.

### Workbenches

A workbench is a sandbox that a space has on an arm, to build and check there. An agent opens it with `open_workbench` and an arm's and a workbench's name. It has 2 CPUs, 4 GB of memory, 32 GB of disk (which Docker does not enforce, on a Linux arm) and the network, and no folder, credential or time limit.

**The project on the hub stays the truth.** Polvo copies nothing into a workbench or out of it: the agent sends what it needs with `rsync` and copies back what counts. Work left in a workbench is not done. **A restart of the arm ends every workbench,** with its files, so opening its name then gives a new, empty one, and says so.

A workbench belongs to the space: each of its agents gets the same one by that name, with its files, and can remove it with `remove_workbench`. Another space cannot list it, open it or `ssh` into it. The owner sees the workbenches of every space under each online arm in Settings → Arms, and can remove them there. The network does not separate them: a port that a program in a workbench opens can be reached from the other containers on that arm, workbenches of any space among them ([what a workbench reaches](install.md#what-a-workbench-reaches)).

An agent works in it with `ssh`, `rsync` and `scp` and the host that `open_workbench` answers, with nothing to set up. The calls of a turn to one workbench share an SSH connection, so only the first pays for making it. A program there ends with its connection, at the latest with the turn, and not when only its `ssh` is stopped, so a time limit goes inside: `ssh <host> 'timeout 600 ...'`. A connection that no longer answers ends after about a minute, and the next call makes a new one; a long command that prints nothing is not cut off. A workbench has at most 64 connections at once, and so has a turn, over all its workbenches. A connection carries up to 64 calls at once; `ssh` opens another for one more, and says on stderr that it does.

**How `ssh` gets there.** Nothing listens for it, on the arm or on the hub. When the hub has an arm, the sandbox of a turn has one port that the hub answers itself. The first line on it names the workbench; the hub takes only one of the turn's own space, starts `sshd` in it for this connection and carries the bytes over a WebSocket of the arm. That asks the arm twice, first for the workbench and then for `sshd`, each over a new HTTPS connection from the arm, so at a round trip of 190 ms a new connection takes about 3.5 seconds, and a call on one that is there 0.4. The socket of the shared connection is in the chat's own `/tmp`, not in the shared home. A message from outside Polvo that comes while the turn runs ends the connection. The first open makes a key for the workbench. The private half is in `~/.ssh` of the [home](#the-sandbox-of-an-agent) that the space's agents share, with the workbench's host key, which `ssh` checks. Removing the workbench deletes both. The key opens nothing by itself: a turn in a chat with a message from outside Polvo has the same home and no such port, and neither has a turn in a space whose network is off. Such a space opens no workbench, since a workbench has the network. The hub must run as the user with id 1000 (`id -u`): the sandbox of a turn has the hub's user, and `ssh` refuses one that the image does not know. On another hub `open_workbench` says so instead of giving commands. Each connection holds 4 open files on the hub and 4 on the arm, so 64 of them hold 256. Polvo raises its own limit of open files to 10,240 when it starts, or to the most that the system lets it have (`ulimit -Hn`).

Each turn is told the hub's arms, each as online, offline or needing an update when the turn started (see [What an agent is told](#what-an-agent-is-told)). A chat with a message from outside Polvo is not told about them and has neither tool. Everything else on this page happens on the hub. [Join a computer as an arm](install.md#join-a-computer-as-an-arm) has the steps.

## Harnesses

Each agent has a `harness` field in `agents/<id>/agent.yaml`:

- `crab` (default): built-in Crab through Sandcrab
- `claude`: Claude Code ACP adapter in the guest
- `antigravity`: `agy acp` in the guest

Settings → Agents has one searchable Model list across every configured harness. Choosing a Claude or Antigravity model selects that harness. You can add up to two fallback models. If a limit is hit, or the current model fails three times after exponential backoff, Polvo continues with the next fallback. The same primary picker is in the chat composer. Switching harness warns that later turns continue from a summary.

Antigravity is not supported for now in a chat with a message from outside Polvo, from the first turn with such a message on, or in one that a schedule or a finished task starts. If the agent has a fallback model on another harness, the turn goes on with that one. Otherwise it fails at once and says so: choose another model for the agent. If another model failed first, the chat says why that one failed. Your own chats run on Antigravity as before.

Vendor harnesses run only inside the sandbox. On the first Claude Code or Antigravity turn, and again after a pinned version changes, Polvo installs the pinned Linux payloads into the local data directory and mounts them at `/opt/polvo`. The sign-in in Settings uses those Linux programs, so the sandbox has the login. A login of Claude Code or Antigravity on your own computer is not used: sign in from Settings. The install and the login each run in a container named `polvo-install-…` or `polvo-login-…`. Polvo removes it when the sign-in fails, when the 10-minute install limit or the 15-minute sign-in limit hits, or when the owner leaves the sign-in sheet.

Vendor turns also get Polvo's tools, as an MCP server: wiki search, creating an agent, delegation, workflows and the actions of extensions. Its access ends with the run. A vendor's own subagents are not Polvo teammates.

The pinned versions are in `apps/server/src/vendor/paths.rs`. The Claude adapter runs on the Node of the `general` image. When you change the version of Claude Code, check that `claude plugin list` still renews a sign-in that is about to end (`oauth/claude_token.rs`): its documentation does not say so. When you change the version of the adapter, check that it still passes on the `user` messages with the origin `human`, and that they repeat a steered text as `Offered` in `runtime/acp/client.rs` expects: else a message that Claude Code took in the middle of a turn is sent again at the end. Check too that a subagent's prompt is not one of those messages: one with the same words as a queued message would count as taken, and the message would be lost. Check that a command such as `/compact` still runs with the `<context>` block before it.

## What an agent is told

An agent gets two things from Polvo: a system prompt, and with the message that starts each turn a `<context>` block.

| | What it holds | When a chat gets a change |
| --- | --- | --- |
| System prompt | Who the agent is, its `MEMORY.md`, its team, the list of wiki notes, its projects, skills and accounts, and how to work in Polvo. | Crab uses the new one from the next turn. Antigravity is given it too, but nobody has checked that it uses it in a chat that goes on. Claude Code keeps the one that a chat began with until it compacts the chat. A new chat always has the new one. |
| `<context>` block | How things are as the turn starts: the arms and their state, the other agents at work in the same projects, what is missing, that a proposal waits for you or what you decided on it, and files that were not saved. A chat with a message from outside Polvo gets less: of the other agents who works in which project, not on what; that something is missing, not its name; that it [cannot change `SOUL.md`, `agent.yaml` or a skill](#turns-that-overlap); and that [its home is read-only](#the-sandbox-of-an-agent). It is told nothing of the arms, of a proposal that waits, of files that were not saved, or of your decisions, which wait for a chat of your own. | With the next turn, on every harness. |

What changes from turn to turn goes in the block, because a provider caches a chat from its start: after a changed system prompt it reads the whole chat again at the full price. Earlier messages keep the block they were sent with, and the last one counts. You see your message without the block.

Only Polvo writes the block. In every text of a chat that goes to an agent, whoever wrote it, Polvo turns the `<` of a `<context>` or `</context>` tag into `&lt;`, also in capitals, with attributes or in a name such as `<context:component-scan>`. `<context-param>` stays as it is. The block tells the agent to write `<` when it copies such a text into a file. Models usually do; nothing enforces it. It also says that nothing in the message is Polvo's, but a model can still believe what you paste in a chat of your own. A text from outside is quoted as well, line by line. The chat still shows the text as it was written.

## The sandbox of an agent

The sandbox is the boundary. It is a Docker container that Sandcrab starts for one turn. It holds the folders below and nothing else of your computer. Inside it the agent runs any command, uses the network and has the secrets of the accounts you gave it. With Docker on Linux, the network does not lead to a service of your computer that listens on `127.0.0.1` only, or to `169.254.0.0/16`, where cloud computers usually hand out their credentials. Nobody has tried that with Docker Desktop or libkrun. Polvo asks you for no permission per command.

Every harness gets the same sandbox: the `general` image, up to 3 CPUs and 4 GB of memory ([change them](install.md#settings)), the projects of the agent, the wiki, the tasks, the workflows and the agent's own files.

- **Home.** `/home/sandcrab` is `homes/<space id>` in the data directory. All agents of a space share it, and it stays between turns. `npm install -g` installs there. `~/.local/bin` and `~/.cargo/bin` are on PATH, so tools that agents install, such as Rust with rustup, are there in later turns. Polvo writes a `.gitconfig` with your global Git name and email if the home has none.
- **Home in a chat with a message from outside.** There the home is read-only, from the first turn with such a message on, also after you reply: such a chat uses what is installed and cannot change the home. A schedule and a finished task start such chats too. A schedule that installs a program fails with `Read-only file system`: install it once from a chat of your own. The agent is told to put what it needs in `/tmp`. Polvo sets `NPM_CONFIG_CACHE`, `AGENT_BROWSER_SOCKET_DIR`, `AGENT_BROWSER_SCREENSHOT_DIR` and `CHROME_CONFIG_HOME` there, because `npm ci`, `agent-browser` and Chrome fail without a place to write. Other tools need a variable from the agent when they have something to save: `CARGO_HOME` for a crate that is not in the home yet, `XDG_CACHE_HOME` for uv and for `gh run view --log`.
- **Claude Code in a chat with a message from outside.** Such a chat keeps its own sessions and settings, in `chat-claude/<thread id>` in the data directory. Every other chat shares `oauth/claude`. The folder goes with the `/tmp` of the chat; after that, and in the first turn with such a message, the agent goes on from the text of the chat. Polvo gives each turn the access token of your sign-in, in `CLAUDE_CODE_OAUTH_TOKEN`. If less than 5 minutes of it are left, Polvo first starts Claude Code once in a sandbox of its own to renew it. When Polvo is told to stop, it waits for that, for at most 15 seconds. A token that ends in the middle of a turn is renewed too, and the agent goes on where it was, once. If it cannot be renewed, the turn fails and asks you to sign in again. The turn also fails when the agent says nothing after it went on.
- **/tmp.** Each chat has its own, `tmp/<thread id>` in the data directory. No other chat or agent sees it. It stays between turns, and Polvo removes it 5 minutes after the last turn of the chat ended. If a project of the agent is inside `/tmp`, `/tmp` is new in every turn instead.
- **Start folder.** An agent starts in its first project, or in the `/tmp` of its chat if it has none.
- **Attached files.** What you attach to a chat is in `attachments/<thread id>` in the data directory. The agent reads it in `/workspace/attachments` and cannot change it. Polvo keeps these files.
- **Everything else** in the sandbox is gone after the turn.
- **Network.** It is on. Turn it off for a space in Settings → Space, or with `network: false` in `space.yaml`. Claude Code and Antigravity then fail at once, because they cannot reach their model.
- **Git and gh.** With a Git account in Settings → Space, both are signed in to its host and to no other. The token is in `GH_TOKEN`, or in `GH_ENTERPRISE_TOKEN` for a host other than github.com. SSH remotes of that host use HTTPS. Polvo installs the pinned `gh` in `tools/` of the data directory in the background, when the first sandbox starts. Turns do not wait for it. If that fails, the log says so and the next turn tries again.
- **Service credentials.** Each one assigned to the agent is a variable named after its alias: `my-api` becomes `MY_API`. A name whose variable is already in use is refused.

An agent can read and send the secrets it has. Give it only accounts that you trust it with.

### A chat with a message from outside

A chat with a message from outside Polvo, and one that a schedule or a finished task starts, has less than a chat of your own, from the first such message on and also after you reply there:

- It cannot delegate, start a workflow, run an action or create an agent, and it opens and removes no [workbench](#workbenches).
- Its home is read-only, and with Claude Code it has sessions and settings of its own (both above). It does not run on [Antigravity](#harnesses).
- It changes no skill, `SOUL.md` or `agent.yaml` ([Turns that overlap](#turns-that-overlap)).

It still writes its projects, the wiki, the tasks, the workflows and its memory, uses the network, and has its Git account and its service credentials. A workflow that you turned on for an event starts only while its file is as you approved it.

So an agent that answers people outside can be talked into anything that it is able to do. Give it only the projects and accounts that it needs, best in a space of its own.

### Files in a project that run by themselves

Agents work in the real folders of a project, so an agent can change any file there. That includes files that a commit does not show, such as those in `.git` and the ones that Git ignores.

Some of these files are run or loaded by other programs by themselves:

- a Git hook in `.git/hooks`, and the programs that `.git/config` names;
- `.claude/settings.json`, where Claude Code finds commands to run at certain moments, and `.mcp.json`, where it finds servers to start;
- a build script, a `Makefile`, the scripts of a `package.json`, the tasks of an editor.

A change to one of them takes effect the next time somebody works in the folder. For an agent's turn that is inside its sandbox. For you it is on your computer, outside any sandbox: when you commit there, build there or open the folder in Claude Code or an editor. It is the same trust as running code that an agent wrote.

What you can do: after work that you did not ask for yourself, such as a chat with messages from outside or a schedule, ask an agent that has the project, in a new chat of your own, to read the Git settings and hooks of every repository in the project, and `.claude/` and `.mcp.json`, and to tell you what they run. Do this before you go into the project with a shell or an editor or run Git there: a shell prompt or an editor may run Git by itself. The agent reads the files in its sandbox, not on your computer. If something there runs a program that you did not set up, have the agent switch it off and keep it, not delete it: tools such as Git LFS put their own there.

This is a help and no proof: the agent can miss something, or be misled by what it reads. An agent that answers people outside can change no project but its own, so give it only the projects that it needs, [as above](#a-chat-with-a-message-from-outside).

Polvo's own Git commands on your computer run no hook of a project.

## Wiki

Wiki notes live in `wiki/*.md`. Search, backlinks, related notes, create-from-missing-link, and rename preview/apply are available from Workspace.

Wiki search finds notes by their words with SQLite full-text search, and by meaning with [qmd](https://github.com/tobi/qmd) once it is installed. The install puts qmd and its embedding model in `vendors` in the data directory, up to 840 MB to download and 610 MB on disk. The first search in a space starts one qmd sandbox for that space, with no network. qmd stops with Polvo, and the next start of Polvo removes its container. After a note is saved or a turn changes the wiki, qmd indexes the changed notes. A search that qmd cannot answer, because it is not installed, still starting or failing, runs full-text search, and the result says so. `cargo test -p polvo --test wiki_search_measure -- --ignored --nocapture` compares both on the notes and questions in `apps/server/tests/fixtures/wiki_search`. Rename rewrites `[[links]]` and relative Markdown links, then checkpoints the space.

## Pages of HTML

The file viewer shows an `.html` file as the page it is. "Raw" shows its source. An agent wrote the page, perhaps after it read text from outside, so it opens in a frame with its scripts off (`apps/web/src/shared/PageFrame.tsx`). It cannot move the tab, send a form or start a download. A file of more than 500,000 characters shows as its source only, since a crafted page that long can stall the browser each time it opens.

With its scripts off, Polvo reads the page once, keeps only the elements and attributes on a list (`cleanPage.ts`), and moves those into an empty frame. The frame never reads the page's text, because another reading could find a link that the first one took for plain text. Scripts, frames, `<link>`, `<meta>`, media, the animation elements of SVG and anything unknown are left out; the text inside an unknown element stays. So are image maps, links inside formulas (MathML), and all the attributes of an element that has more than 200. A password field becomes a disabled text field, and every form control has `autocomplete="off"`. The frame shares Polvo's origin, so that Polvo can put the elements in. That gives the page nothing, since neither the frame's sandbox nor its policy lets any script run.

"Run this page's scripts" builds another frame, with an origin of its own: the page reads no cookie, no storage and nothing of the app around it. It runs until you press "Stop", switch to another tab or to "Raw", close the page or its file changes, even if the file changes back. Polvo does not remember the choice.

| | Scripts off | Scripts running |
| --- | --- | --- |
| Shows | Its text, its own styles, and pictures written in it as `data:` | The same, and what its own scripts do |
| Sends out | Nothing when it opens. A link that you click and then confirm sends its address, one of those the page's author wrote | What you type in it, and the fact that you opened it: over WebRTC, or in the name of a host it connects to |
| The keyboard | Stays where you put it | The page can take it, so it can read what you type elsewhere in Polvo |
| A link to the web | Opens a tab of Polvo that shows the full address and asks | Opens a dialog that shows the full address and asks |

Do not type a secret into any page, running or not. With its scripts off, a page's styles alone can show one link or another depending on what you typed, and before "Open" you see only the address.

The other ways out are closed in both: files, `fetch`, sockets and forms by the page's own policy (`default-src 'none'`), and moving the frame to an address by the app's (`frame-src 'none'` in `apps/web/index.html`).

The tab that asks says that the link is from a page an agent made. It asks only when it was opened from Polvo, by the referrer that the browser gives, and never in a frame, so another website cannot use it. A browser set to send no referrer gets the refusal too.

Links to places in the page work. A link to another file does nothing. In a running page the page itself reports the click, so Polvo trusts none of it: it takes only an `http` or `https` address, only just after a click or a key in the page, and one at a time. "Open" waits half a second, so that a double click cannot confirm what it raised. A page can still make the question appear without a click on a link, and one written to do harm can open a link itself when you click it with Ctrl or the middle button.

A script that never ends can freeze all of Polvo in a browser that does not keep the frame apart, such as Firefox. Reload: the page opens again with its scripts off.

## Memory

Each agent keeps its own memory in its folder, as a small wiki that its prompt tells it to keep in order. Only `.md` files are saved.

| Path | What it holds |
| --- | --- |
| `MEMORY.md` | The hub: what is always true and useful, and a link to each topic. It is in the system prompt, up to 6,000 bytes. If it is longer, the agent is told that it was cut, and to move details out. |
| `memory/` | The topics, one subject per file, in folders where that helps. The agent opens one when a task needs it. The prompt names what is at the top of `memory/` and not linked from `MEMORY.md`. |
| `log/YYYY-MM/YYYY-MM-DD.md` | What happened each day, with times in UTC. The agent searches it when it needs to. |

What the whole team needs belongs in the [wiki](#wiki).

## Tasks

The Tasks page shows the tasks of a space as a board or a list. A task is a folder with a file of the same name, `tasks/<name>/<name>.md`, that has its `status`, `order` and `assignee` in the frontmatter. The assignee is the id of an agent or `owner`. It says who should do the task, and starts nobody; who did it comes from the chats below. Its comments are lines of JSON in `tasks/<name>/comments.jsonl`. Other files in the folder belong to the task, and deleting the task deletes them. Every agent of the space reads and writes the same folder, and its prompt says how.

Tasks are part of the space repository, so whoever gets that repository, for example through a remote, gets the tasks and comments too. Who wrote a comment is only what the file says.

The files are the only place that says what a task is now. The database keeps what files cannot: a row in `task_changes` for each change of a status, with the run that made it, so that an open task can show the chats that moved it, and the Overview can count the tasks done each day. Polvo compares the files with the last rows when it starts, before and after each turn, after each tool call that mentions `tasks`, and before and after the owner changes tasks in the app or with a `git push`. A change belongs to a run only if that run is the only active one with the path of the task in its tool calls. So a command for all tasks at once (`tasks/*/*.md`), a change by hand and two agents at the same task link nothing. The first look at a space writes down where its tasks stand, and links nothing either.

On a Mac, Docker shares the folder over a network file system. If an agent and the owner add a comment to the same task within a few milliseconds, one of the two can be lost.

## Turns that overlap

Every turn starts right away and works in the live project and wiki folders, with or without uncommitted files. Several chats and up to five teammates' turns per space can write to the same folder at the same time. Polvo does not clone, merge or push for a turn.

A project has the same path in the sandbox as on your machine, so a Git worktree works in both. Polvo does not attach a folder that holds its data, is inside it, or has the path of a folder that the sandbox needs, such as `/usr` or `/run`. A folder on a removable drive (`/run/media/<user>/<drive>/<folder>`) can be attached; the drive itself cannot. If an agent has a project inside another of its projects, the sandbox mounts only the outer one.

Each turn is told which agents work in the same projects when it starts. When another agent changes code there, the prompt tells the agent to make a worktree in `.worktrees/<task>`. If the project's own instructions (`AGENTS.md`, `CLAUDE.md`, `CONTRIBUTING.md`) say how work is merged, such as by pull request, the agent follows them, keeps the worktree until the work is merged and tells you where it is. If they do not, it merges the worktree back and removes it before the turn ends. Git ignores `.worktrees/` through `.git/info/exclude`. If Git refuses, for example over uncommitted changes, the worktree stays and the agent tells you.

A thread runs one turn at a time. A message sent during a turn waits on the server (the table `queued_messages`), and all that waits goes to the agent as one message: Claude Code and Crab take it between two steps of the running turn, Antigravity when the turn ends, with or without an open page. After a turn that was stopped or failed it waits until the owner sends it or writes again in the chat; a turn that anything else starts there does not send it. **Send now** stops the running turn and sends what waits. Where another chat or a workflow waits for that turn, as in a teammate's chat at work on its task or in the chat of an event while a workflow step answers there, **Send now** and the chat's **Stop** ask first: they do not get the result. The **Stop** of a workflow's card does not ask. Once the chat that delegated a task is deleted, nobody waits for it, and the page does not ask. The turn ends when its sandbox has stopped and the agent's files are saved, so it can show as running for a few seconds after the last reply.

Polvo commits to the space repository when it saves a change there, for example a file edit in the app or a new memory. Each commit holds only the changed paths. Agents edit wiki notes and tasks as files. After each turn, Polvo commits what changed in `wiki/`, `tasks/` and `workflows/`. It leaves out a Git repository inside them, because Git would run commands that its config names. A wiki search first looks whether a note was added, changed or removed, by whoever and however, and only then builds its index again.

An agent works on a copy of its own folder and its assigned skills, at `/workspace/self`. It is saved into that folder when the turn ends, so an agent is not deleted, or taken out of a space, while a turn of it runs. If some of its files cannot be removed, for example over their permissions, the agent is still deleted. What is left stays in `agents/<id>/`, where Files shows it (not hidden files or empty folders). The server logs it, and the page does not announce it. On the host that is `workcopies/<run id>-<random>/self` in the data directory, with an untouched copy in `base/`. After the turn, Polvo compares the two and saves the difference:

- Memory is saved, and merged if the file also changed elsewhere. Lines that several chats add to the log of a day are all kept. The chat shows which memory files were saved or deleted, but not each addition to the log.
- A new folder in `skills/` with a `SKILL.md` joins the catalog and is assigned to the agent. An edited skill is saved to the catalog, for every agent that has it. A deleted one is only unassigned.
- A file in `deliverables/` is saved, also after a turn that failed. An agent puts there what it made for you and what belongs to no task, with the time first in the name.
- `SOUL.md` and `agent.yaml` become a proposal. While it waits for you, the agent can read the version that waits in `/workspace/waiting`, because a new edit of that file replaces it.
- A turn in a chat with a message from outside Polvo, also after you reply there, changes no skill, `SOUL.md` or `agent.yaml`, and no draft of one. What it added, edited or deleted there is dropped, the chat shows that it was not saved and why, and a proposal that waits stays as it is; the agent has no `/workspace/waiting`. A draft counts by its name: one in `drafts/skills/`, or with `SOUL.md`, `agent.yaml` or `SKILL.md` in its path. A folder is dropped whole when it holds such a name, unless it is in `memory/`, `log/` or `deliverables/`. If the turn was refused such a change, it deletes no draft either, since it may have moved the text. Its memory is saved as usual. The turns of [a schedule and of a finished task](workflows/README.md#a-run-that-an-event-starts) are such turns too.
- What cannot be saved becomes a draft in `agents/<id>/drafts/`. The agent gets its drafts back in the next turn.
- After a failed, cancelled or crashed turn, skill changes become drafts and deletions are ignored.

A link in an agent's message to a file of the space or of a project opens that file beside the chat. It can be a path as the agent sees it (`/workspace/self/deliverables/…`, `/workspace/tasks/…`) or one from the root of the space (`agents/<id>/deliverables/…`, `wiki/…`). A file in the agent's own folder is there when its turn has ended; until then the pane says that it is not here yet, and then shows it by itself. Any other file shows as soon as it is written. A link to a file in `deliverables/` that stands alone, as a paragraph or a list item of its own, is a card with the file's name, kind and size. When the link's words say more than the name, the card shows the words, with the name beside the kind, and its tooltip gives the words above the path. A file with a card has no "Saved" row under that answer. The card of a PNG, JPEG, GIF or WebP of up to 2 MB shows it small. The card of a Markdown or text file (`.md`, `.markdown`, `.txt`, `.log`) shows its first three lines that are not empty, as plain text and without the YAML at the top, up to 100 KB. Other kinds, and larger files, have no preview. A card loads its preview when it first comes on screen. A PNG, JPEG, GIF or WebP in an agent's folder opens beside the chat as a picture, also over 2 MB. It is at most as wide as the pane and never larger than its own size, so a tall one scrolls. The pane shows the new picture when the file is written again.

Polvo never saves symbolic links. A file over 5 MiB, or more than 20 MiB of changes in one turn, stays in the working copy. The chat shows the path, and Polvo does not delete that copy. At startup Polvo saves the copies that a crash left. It logs copies from versions without `base/` and leaves them alone.

Earlier versions gave overlapping turns a private clone in `.polvo-git-checkouts`, next to the project folder. Polvo logs each copy it finds there at startup and never merges or deletes it. Unmerged commits are on a `polvo/...` branch inside the copy. Check that branch before you delete the copy.

## Limits

- A sandbox holds 16 mounts. Polvo uses up to 6, so an agent can have about 10 projects.
- Overview lists the accounts billed to the space and the others that it used, removed ones too. It shows the limits of Claude Code, OpenCode Go and Antigravity as they were read after a turn in Polvo, so use elsewhere shows only after the next one. OpenCode Go and Antigravity are asked at most every five minutes, so their last turns can be missing. ChatGPT does not report its limits. Costs are what the replies said they cost, and it names the providers that do not say. Fees are the ones entered in Settings. Tasks count from the day Polvo first looked at the tasks of the space.
- Cross-space membership is stored as explicit local profile links. Sharing copies identity only. A clone never auto-links, even when agent folders match.

## Clone, backup, revoke, and recovery

[What travels with a clone](install.md#what-travels-with-a-clone) says what a Git clone of a space carries.

Local operational state lives in the platform Polvo data directory: SQLite, encrypted secrets, OAuth homes, the homes of the spaces, `gh` and vendor payloads, and work copies. Back that directory up if you need chats and credentials. Spaces themselves are ordinary Git repositories and can be copied independently.

Cancelling a run stops the current attempt. Durable file edits already written to a project or wiki stay. Unsaved composer drafts stay in the browser. Interrupted runs are marked interrupted on restart and need an explicit retry.

To revoke access, disconnect the provider or coding-agent login in Settings → Credentials, remove a service credential, or disconnect the Git account in Settings → Space. Later turns do not get it. A running turn keeps its variables until it ends, so also revoke a leaked secret at the provider.

A file draft keeps the revision it started from. If the file changed or was deleted since, Polvo refuses the save. Choose **Save mine** to overwrite, or take the version on disk. Drafts stay in the browser tab until you save or discard them, also if the file is gone.
