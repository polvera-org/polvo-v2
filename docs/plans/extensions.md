# Extensions

Issue #19. How people connect Polvo to other services and add to it, without all of that living in the core. This is a plan. Built so far: reading a manifest with actions, credentials and settings, running one action in its sandbox (`apps/server/src/extensions`), connecting an extension in a space on its page in Settings, the `action` step of a workflow ([docs/workflows](../workflows/README.md)), the `run_action` tool of the agents, and the first extension, Slack, with `slack.post`, a skill and an example workflow ([docs/slack.md](../slack.md)). For events: the manifest keys `webhook`, `events` and `receive`, the check of a signature, running `receive` in its sandbox, the webhook route, which checks a request and saves it, Slack's `receive.py`, the owner's rules, on the settings page of the extension (which workflow an event starts, and who may start it), a workflow run that an event starts, with `chat: origin` and a silent end, the worker that turns a saved request into such runs, the webhook address on the settings page, and `slack.post`, which answers where the message came from. For Polvo's own events: the page Automations in the left strip, where the owner sets schedules and turns workflows on for them and for a task that is done, the clock that raises the event of a schedule when it is due, and raising the event of a task that moved to done. Not yet: a check of the events with a real Slack workspace; and an extension's skill does not reach the agents by itself.

## Decision

**Build a small extension system, on top of workflows, and shape it with a real one: Slack.**

An extension is a folder. It brings what is specific to one service: skills, actions, events, settings and, later, a page. The core brings what they all share: receiving an event, running an action in the sandbox, and one screen to connect and turn things on.

Why now:

- **People ask for it.** The first requests are for Slack, Linear, Cal.com and Chatwoot. Slack comes first. Cal.com and Chatwoot are the check that the format is general. Linear waits, because Polvo has its own tasks.
- **Builders want to change their tools** in ways that should not be our work or part of the core. A small core that people can extend is a large part of why pi, DeepSeek Harness and Hermes Agent are popular.
- **Workflows already do the hard part:** steps, retry, cancel and recovery after a restart.

## How it works

| Direction | Example | How |
| --- | --- | --- |
| Service to agent | Someone mentions the bot in Slack | An **event** starts a workflow. Its step is an agent's turn. |
| Agent to service | The agent creates a Linear issue | An **action**: a program that an agent can call, and that a workflow can run as a step |

One action is written once and used both ways. An agent calls it when it decides to. A workflow runs it when it must always happen, such as posting the answer back to the thread.

```yaml
# workflows/answer-in-slack.yaml
steps:
  - id: answer
    type: agent_turn
    with: { chat: origin }
  - id: reply
    type: action
    depends_on: [answer]
    with: { action: slack.post }
```

The file does not say what starts it. The owner does, in the settings: this event, this workflow, this agent. Several workflows may listen to one event, and each gets its own run.

### What workflows have, and what is missing

All of it is in Polvo. Sandcrab does not change.

| Piece | Today | Missing |
| --- | --- | --- |
| Start from an event | The engine takes any input | Polvo starts the run with the event as its input |
| A run that no chat started | `agent_turn` finds its space through the chat that started the run, and fails without one | An event's run belongs to the chat of its conversation, or to a new one |
| A conversation | A step always starts a new chat | `chat: origin` runs the turn in that chat, so a second message in a thread continues it |
| The end of a run | The chat that started it gets a message and one more turn | The end of an event's run starts no turn |
| Actions as steps | Step types are fixed when the server starts | One step type, `action`, for every action |
| Actions as tools | Polvo's tool list is fixed in Rust | One tool, `run_action`, the same on all three harnesses. Without a name it lists the actions of the space. |
| Long answers | A teammate reads the last 12,000 characters of a step's output | An action gets the whole reply |

## The folder

```
extensions/slack/
  extension.yaml     api, title, icon, credentials, settings, webhook, events, actions
  skills/slack/      how an agent uses the service well
  receive.py         turns the service's message into an event
  actions/           one small program per action
  workflows/         examples to start from
  page/              optional, later
```

- **Every part is optional.** An extension may bring only a skill, or only an action.
- **Names.** The id of an extension is its folder name: lowercase letters, digits and `-`. Its events and actions are `slack.mention` and `slack.post`.
- **Version.** The manifest starts with `api: 0`, which may still change. It becomes `1` when the format is fixed. Polvo refuses a version or a key that it does not know.
- **Where it is.** `extensions/` is in Polvo's data folder, once for the whole install. Each space connects an extension for itself, with its own credentials.
- **What comes with Polvo.** Slack is in `extensions/` of the repository and built into the binary. The folder of such an extension is Polvo's: each start writes it into the data folder again, whole, so a release updates it and a change made there is gone at the next start. A copy under another name is an extension of its own, which Polvo never writes. Polvo writes the folder itself, at its start; still no sandbox of an agent mounts `extensions/`.
- **Icon:** a name from our icon library, or an SVG file in the folder.

### Actions

An action gets one JSON object on stdin and answers with JSON:

| Key | What it holds |
| --- | --- |
| `input` | What the agent passed, or the step's `input`. Without one it is empty: what the run was started with is never the input |
| `event` | The event that started the run, if one did |
| `results` | The output of the steps before it |
| `settings` | The extension's settings in this space |
| `credentials` | The extension's secrets in this space |

So `slack.post` can answer a Slack thread, and can also post to a fixed channel after a Linear event. It reads `text`, `channel` and `thread` from `input`, and `result` to name the step whose result it posts. Each has a next place to look: the text is else the result of the one step before it, and the channel is else the setting `channel`. `receive.py` puts `channel` and `thread` in the `data` of an event, and `slack.post` looks there after `input` and before the settings, but only for an event of Slack itself (`slack.…`), since the same words in the data of another extension mean something else. It takes no thread from there when the `input` names a channel; only the two programs of the extension know these names. An action may answer `skip` with a reason, which is enough for "only when…" without a filter language: in a workflow the step is then skipped, and so is every step that depends on it, as after a `condition` that is false. Programs ignore keys they do not know, so Polvo can add some later.

Each call runs in a fresh sandbox with the extension's own folder (read-only), its data folder, its credentials, and nothing else of the space. It has the Python and Node of the image, the network setting of the space, one minute, and 1 MiB of output. At most two actions run at once in the server; the others wait. Polvo masks the extension's secrets in what it prints: it reads the JSON first and then masks every text, key and number in it, and it masks an error before it keeps its end. A secret of fewer than 4 characters is not masked. Polvo follows no link at `extensions/<id>` or at its `extension.yaml`, so nothing outside `extensions/` is read or given to a program.

**An agent calls an action with `run_action`,** the same tool on Crab, Claude Code and Antigravity: `{ action: slack.post, input }`. Without `action` it lists the actions that the space can run now, each with its description. The agent gets `answer`, the masked JSON, or `skipped` with the reason, or the error; the refusals are those of the step, in the same words.

- **The call waits for the action,** up to about two minutes. A call that has not started after 60 seconds, because two other actions ran or its sandbox was slow, fails and says that nothing was run, so the agent can call again. **One limit holds on every harness:** a call of a Polvo tool has 170 seconds. That is more than the longest call (60 seconds to start, the action's minute, 30 seconds to stop its sandbox) and less than the shortest wait of a harness for a tool (Antigravity 180 seconds, Sandcrab 300). The MCP proxy of Claude Code and Antigravity gives up then and closes its connection, and a call whose connection is closed is stopped, so no action goes on behind an agent that was told of a timeout. The calls of one turn run side by side on all three harnesses, so each has this time for itself. The `input` is at most 64 KiB, as that of a step.
- **A turn that is cancelled or over stops its action,** and on all three harnesses it ends only when the action's sandbox is gone. So what starts after a turn, a Retry or the next message, never works beside an action of it.
- **A turn in which an action ran is not tried again by itself.** An agent with fallback models tries a failed turn again, up to three times for each model, and a new attempt starts the turn from its beginning: it could call the action again. So once the program of an action has started in a turn, a failure of that turn is its end: no other attempt and no other model, the error says why, and the owner decides. A call that was refused or that waited too long has run nothing and changes nothing. The `retry` of an `agent_turn` step keeps the same rule: when an action ran in the step's turn, the step fails with that error and starts no other turn, and Retry on the card runs it again. A step that cannot tell, because the database could not be read or the chat of the turn is gone, does not try again either. After a restart Polvo knows only that the turn called `run_action`, and that is enough to not try it again. Two things stay open. The owner can send the message again, and the new turn gets the texts of the chat only. And `delegate_task` and `run_workflow` have no such rule yet: a turn that is tried again may call them again.
- **Who may call it** is decided where every tool call comes through, `execute_scoped_tool_with` in `runtime/tools.rs`, which refuses what only the main agent may call. The same place refuses `delegate_task`, `run_workflow`, `run_action` and `create_agent` in a chat with a message from outside, and `tool_definitions` beside it does not tell such a chat about them.

**An action is never repeated by itself.** An `action` step takes no `retry`. If Polvo restarts in the middle of one, the step fails and says that it may already have run, and the owner decides: Retry on the card runs it again. Otherwise one answer could be posted twice. A step is written down as started when its sandbox is up and its program starts, not while it waits, so a restart before that runs it. Stop on the card is over when the action's sandbox is gone, so a Retry after it never runs beside the one that was stopped.

### Events

1. **The core checks and saves.** The manifest names a signing scheme and the credential that holds the secret (`webhook: { signing: slack-v0, secret: signing_secret }`). The core knows each scheme: what is signed, how the signature is written, whether there is a time, and the service's setup challenge. For `slack-v0` that is HMAC-SHA256 over `v0:<time>:<raw body>`, sent within the last five minutes. For `hmac-sha256` it is HMAC-SHA256 over the raw body, as hex, with no time and no challenge. Many services sign that way and differ only in the name of the header, so there the manifest names it (`signature_header`), and an extension for such a service needs no change of the core. That is all a manifest says about a scheme: a service that signs in another way adds a scheme to the core. Then it saves the event and answers. Slack waits 3 seconds and Linear 5, so nothing else happens before the answer. A service's setup challenge is echoed as plain text, also only after the check.

   The address is `/webhooks/<token>`. The token is random and belongs to the connection: it names neither the space nor the extension, a change of the connection keeps it, and removing the connection ends it. The settings page shows the address to the signed-in owner, and nothing else does. The route has no login. It reads at most 256 KiB, and every request it refuses gets the same `401`, whether the token is unknown or the signature is wrong. A request is saved once: the same signed request sent again is answered and not saved. A retry that is signed anew, as Slack's is, is saved, and dropped later by its `id`.
2. **`receive` translates.** This program runs in a sandbox with no credentials and no network, for at most 15 seconds and 64 KiB of output. It reads `{ headers, body }` on stdin and turns it into one JSON object `{event, id, conversation, from, text, data, restricted}`, or into `null` for nothing. `data` and `restricted` may be left out; `restricted` is then false. The body passed the signature check. The headers are only those of the signature and the time, `content-type`, and those that the manifest names (`webhook.headers`); no other is saved. A name that may hold a credential or the webhook's address is refused in the manifest, because a proxy may have added it. Only the body and the time, if there is one, are signed, so it trusts nothing else in the headers. Only it knows what a Slack thread is. Its output is a stranger's: the core refuses an unknown key, an event that the manifest does not declare, and an `id`, `conversation` or `from` that is empty, longer than 256 characters, or holds a control or an invisible character. It removes control characters other than new lines and tabs from `text`, and an error of `receive` is kept as at most 400 characters without them.
3. **The core decides.** It drops repeats, checks who may start work, and starts the workflow.

One conversation runs one message at a time, in the order they came. With several workflows for the event, all of one message run, one after the other, before the next message. What was saved and not started before a restart starts after it. When `receive` fails, the event is dropped and the settings say why. When it cannot run at all, because the sandbox does not start, the event stays and is tried again, at the latest a minute later; until that works the settings say that it waits, and why. A workflow that changed or cannot run holds the others of its event, and the settings say which one waits for which. The error of an event that failed stays there until another event starts a run. What an event said is deleted from the saved requests when its last run has ended; its id stays for two days, to know a repeat.

### Who may start work

One rule in the core, for every extension. An event names its sender. It starts work only if:

- the sender is on the allowlist of that extension in that space, or
- the owner opened the extension to everyone, and `receive` did not mark this event as `restricted`.

Polvo asks when the event comes and again when its run starts, so an event that waited does not start after the owner took its sender off the list.

An event from a service that names no sender starts nothing. The list holds ids, not names, because people can change their names. It starts empty and is kept in the database, where no agent can change it. People who were refused appear in the settings with an **Allow** button, so nobody has to look up an id; Polvo keeps the last 50, with the start of what they wrote. Removing the connection removes the list.

For Slack that gives:

| Where | Who gets an answer |
| --- | --- |
| A channel, when the agent is mentioned | People on the allowlist, or everyone if the owner opens it |
| A channel shared with another company | People on the allowlist, always |
| A direct message | People on the allowlist, always |

The agent answers by itself, with no draft to approve. In a channel every message must mention it, also inside a thread. Following a thread without that would mean receiving every message of every channel the bot is in.

**The list decides who starts work, not whose words the agent reads.** An allowed person can ask about a thread, a file or a link that a stranger wrote.

### Data

An extension that needs to remember something asks for it (`data: true`). It then gets a folder of its own for each space, in Polvo's data folder, that only its own actions see, one at a time. A SQLite file is the usual choice; Polvo never opens it. Removing the extension from a space removes the folder. Many extensions need none.

Polvo's own database stays closed to extensions: it holds every space, and its tables would become an API that we could no longer change.

### Settings page

Every extension gets a page in Settings. The manifest lists the fields (text and secret; more kinds when one is needed) and Polvo draws them with its own components, so they look right in both themes and need no code. The page also shows which events are on, the allowlist, the last event and the last error. The list of extensions marks one whose events cannot start their workflow.

```yaml
credentials:
  - { key: bot_token, label: Bot token, help: "It starts with xoxb-. Slack shows it under OAuth & Permissions." }
settings:
  - { key: channel, label: Default channel }
```

The list says what a field is: a secret under `credentials`, plain text under `settings`. A key is lowercase letters, digits and `_`. A field may have `help`, one line that the page shows under it. The `description` of an action is plain text and not Markdown: the agents read it, and the page shows it as it is. A space is connected when it has given every credential; a setting may stay empty. The one exception is the secret that `webhook` names: without it the space receives no events, and the actions work. So an action must not depend on that secret: a manifest does not say which credentials an action uses, so Polvo cannot tell and runs it without. When a newer manifest asks for one more, the page says which is needed, and no action runs until the owner gives it. Polvo keeps the secrets encrypted in its database, like the key of a provider account, and never sends one back to the page: the page learns only that it is set. A value that the page does not send stays as it was. Removing the connection removes the secrets. When the folder of a connected extension is gone, the page still lists the connection, so that the owner can remove it.

### Page in the left strip

An extension can add its own page and icon to the left strip. It is a static page in a sandboxed frame without the owner's session, the way MCP Apps and VS Code do it. Polvo gives it the theme colours and read-only data of one space through a few messages, with the same JSON as Polvo's own API.

The frame exists: `RunningFrame` in `PageFrame.tsx` runs an `.html` file of the space in it ([its rules](../how-it-works.md#pages-of-html)). An extension's page uses the same one, with no rule loosened.

Slack does not need one, so it comes later.

## The security line

- **Extension code runs in the sandbox.** Never in the server, and never as a script in the app's own page: a script there acts as the signed-in owner in every space.
- **An extension's files are not the owner.** An icon or page opened at its own address gets the `sandbox` header that attachments already have.
- **No sandbox of an agent mounts `extensions/`.** An agent can write an extension, but only as a proposal that the owner accepts.
- **The owner turns on each event.** Agents can write workflow files, so Polvo approves the exact content. The owner reads the file and sends back the SHA-256 of its exact bytes, so an edit just before the click is not approved. If the file changes, events wait and Polvo asks again. It asks again too when an agent makes an agent with the id of one that the workflow names and that was removed, because the new one can have other projects. A file with an invisible or direction-changing character, or with a YAML code for one, is refused: the owner would approve text that they cannot see. What the owner changes later, such as the projects of an agent, does not ask again.
- **Text from outside is not an order from the owner.** It has its own message role, `outside`, with the service and the sender, also when the sender is on the allowlist. A chat with such a message, or with a task about one, cannot delegate, start a workflow, run an action or create an agent, also after the owner replies in it: its agent is not told of those tools (`delegate_task`, `run_workflow`, `run_action` and `create_agent`), and a call is refused. An answer to Slack from such a chat is an `action` step of the workflow that the owner approved. Each turn that such a message starts tells the agent the service, the sender, and that it is not from the owner. Every line of its text is quoted with `> `, there and in the history that a new model gets, so no line can pass for the owner's. The agent's replies in such a chat load no image: its address shows as a link, because a stranger can make the agent repeat one and would learn that the chat was opened. The text never enters the prompt of another chat: where an agent reads who else works in its projects, such a chat is only "a conversation from slack". Such a message never goes through `queued_messages`, which sends what waits as the owner's: when the chat is busy, its event waits.
- **An event starts only so much work.** The limit on teammates at work in a space holds for events too, and events get at most two of the five places. Each extension also starts at most 60 runs an hour in a space: over it, events are dropped until there is room, and the settings page says so. Kept ones would only go on later. This ends a loop between two bots.
- **The space is the boundary.** Every agent in a space can use the actions connected there, except in a chat with a message from outside. An agent that strangers can write to can be talked into anything it is able to do, and can write to its memory and the wiki. It gets its own space, with few credentials and no private projects. The screen that turns an event on lists what every agent of the workflow can reach, with what all agents of a space share: its home folder, where any of them may have left a login, and the login of the model account.

## First steps

Each step is something people can use.

1. **Agents know their skills.** Put the name and description of each assigned skill in the prompt. Today an agent is told to read a skill before a task it covers, but not which skills it has. Extensions bring skills, so this comes first.
2. **Actions.** The folder, credentials, the settings page, `run_action` and the `action` step. Agents and workflows can post to Slack. No public address is needed yet.
3. **Slack events.** Workflow runs are already in Polvo's main database (#143), so events, runs and chats are saved together. An answer to a mention or a direct message, one chat per thread, and the allowlist. The owner pastes a bot token and a signing secret; there is no OAuth.
4. **Schedules, then Polvo's own events,** start workflows by the same path: every morning, a turn that ended, a task that moved. They are part of the core and need no extension: the owner picks the time or the event, the workflow and the agent. So that they share everything of step 3, a built-in extension `polvo` declares these events, with nothing in it but `events`. It is connected in every space and cannot be removed. No service sends them, so there is no allowlist to keep: the connection is open to everyone, and only the server can raise its events. A chat that one starts is a chat with a message from outside, like one that Slack started: the title of a task may be an agent's or a stranger's words. Declared so far: `polvo.task-done`. A turn that a workflow started raises no event, so a workflow cannot start itself again and again. The owner sees none of this as an extension: the page Automations in the left strip holds the schedules and the task that is done. Triggers of other extensions stay on their pages for now.
5. **Fix the format** as `api: 1` and write the guide, so that others and agents can build their own. A second real extension comes first, as the test: Cal.com or Chatwoot. [The guide for `api: 0`](../extensions.md) describes the format as the code reads it today, and lists where it bent: start from that list.
6. **Pages** of extensions in the left strip.

Events arrive by webhook only, so Polvo needs a public address. Slack's Socket Mode, which works without one, is a second way to receive events and is left out.

### Later: Linear

Polvo has its own tasks, so Linear waits until someone needs it. The format already fits it, on paper:

- An issue given to an agent arrives as an *agent session*: one session is one conversation, so one chat.
- Linear wants a first sign of life within 10 seconds, so the workflow starts with an action that says "reading the issue".
- An app token can be had from an id and a secret alone, and lasts 30 days. Linear's docs describe that for automation, not for agents, so first try by hand whether such an app can be given an issue. If not, Polvo needs an OAuth login for it.

### Known limits

- When a run fails, the Slack thread stays silent. The chat in Polvo shows the message, the error and a Retry button.
- A person cannot stop work from Slack, only in Polvo.
- A service that signs in another way than `slack-v0` and `hmac-sha256` needs a change in the core.
- With `hmac-sha256` no time is signed. Who has a copy of a signed request and the address can send it again once Polvo has forgotten it, after two days at least, and it starts the same work again.
- Whether to accept a service that does not sign at all is decided in step 5.
- Old runs are kept.
- A second workflow for the same event with the same agent posts the message in the chat a second time, and so does another try of a `chat: origin` step. It gives nobody more power.
- A sandbox that is lost while `receive` runs counts as a failure of `receive`, so that message is dropped: the message may be what broke the sandbox.

## The wiki stays in the core

The wiki is how the team shares what it knows. Every agent's prompt has its map, every sandbox mounts it, and links, search and tasks use it. As an extension it would need to reach deep into the server, and an API that wide is what this plan avoids. DeepSeek Harness shows where "everything is a plugin" leads.

What people may want to change is the method, not the folder. So:

- **How agents keep the wiki** (when to write a note, how to structure it) can move from the built-in prompt to a skill that a space can replace. This is where other methods for an LLM wiki fit.
- **The graph** can become an extension page once pages exist, if someone wants a different one.
- **Search by meaning** is already optional.

## Logs

Logs is a view, not a recorder. Turns, tool calls and usage are already in the database, and Crab also writes a detailed session file. It needs an endpoint that reads a turn as a trace, and a page. The page is a part of Settings (`apps/web/src/domains/logs`), in the app's own components; the frame for extension pages comes later.

`GET /api/v1/spaces/{space_id}/runs/{run_id}/trace` is that endpoint ([the contract](../../contracts/v1/CHANGES.md), [an example](../../contracts/v1/examples/trace.json)). It records nothing: it reads the turn, its messages, its tool calls, its usage records and the turns it gave to teammates, and there is no switch. What a trace holds depends on the harness:

| Harness | Usage | Tool calls |
| --- | --- | --- |
| Crab | One record for each answer of a model | With input and output |
| Claude Code, Antigravity | Mostly one record for a whole turn | With input and output, under the names the harness gives them |

Long texts of a tool call were cut when they were saved, and the reply is kept as whole messages, not as the pieces that streamed. A record of usage has the time its answer ended and no start.

Two parts of #18 cannot be met as written: tool calls are always saved, because the chat needs them, and Claude Code and Antigravity mostly report usage once per turn, not per model call.

## What we learned from other tools

Read in source on 2026-12-23: [pi](https://github.com/earendil-works/pi) at `de096f31c70a`, [DeepSeek Harness](https://github.com/deepseek-ai/deepseek-harness) at `e018ed8b99ec`, [Hermes Agent](https://github.com/NousResearch/hermes-agent) at `7cc97ea7350a`. Claude Code, MCP Apps, OpenCode, VS Code and Obsidian from their docs.

| | An extension is | It runs | What it cost |
| --- | --- | --- | --- |
| pi (terminal) | One TypeScript file | Inside pi, with all rights | About 55 breaking changes in its changelog |
| Pi Roam (pi's web app) | A folder with `plugin.json`; parts found by name | Split between server, worker and page | 45 built-in plugins, 28,000 lines of docs |
| DeepSeek Harness | An npm package with a YAML patch | Inside the server and the main page | 318 upgrade guides in about four months; a plugin can override the sandbox settings |
| Hermes Agent | A folder with `plugin.yaml` and Python | Inside the agent and the main page | About 35,800 lines of plugin code; 3,300 catalog entries reviewed by hand |
| Claude Code | A folder; parts found by name | Hooks are separate programs that get JSON on stdin | A large surface, but hooks do not depend on a language |

- **Copy:** a folder with a small manifest; programs that speak JSON; an agent that can write its own extension.
- **Avoid:** code inside the server or the page, a wide API, and a fixed format before real use.

## Not building

- A marketplace, installs from npm, signing or a scanner. Folders and Git are enough until strangers share extensions.
- Hooks inside the agent loop. Polvo runs three harnesses and owns one of them.
- Extension points for harnesses and model providers.
- MCP servers as extensions, for now. Sandcrab's MCP client runs in the Polvo process, so it would ignore a space whose network is off.
- A filter or template language in workflows, extensions that depend on each other, and roles or groups for who may start work.
- An API for extensions to change Polvo's data.
