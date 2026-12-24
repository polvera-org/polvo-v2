# Extensions

Issue #19. How people connect Polvo to other services and add to it, without all of that living in the core. This is a plan: nothing here is built yet.

## Decision

**Build a small extension system, on top of workflows, and shape it with two real extensions: Slack first, then Linear.**

An extension is a folder. It brings what is specific to one service: skills, actions, events, settings and, later, a page. The core brings what they all share: receiving an event, running an action in the sandbox, and one screen to connect and turn things on.

Why now:

- **People ask for it.** The first requests are for Slack, Linear, Cal.com and Chatwoot. Slack and Linear come first; the other two are a check that the format is general.
- **Builders want to change their tools** in ways that should not be our work or part of the core. A small core that people can extend is a large part of why pi, DeepSeek Harness and Hermes Agent are popular.
- **Workflows already do the hard part:** steps, retry, cancel and recovery after a restart.

## How it works

| Direction | Example | How |
| --- | --- | --- |
| Service to agent | Someone mentions the bot in Slack | An **event** starts a workflow. Its step is an agent's turn. |
| Agent to service | The agent creates a Linear issue | An **action**: a tool the agent finds by search, and also a step in a workflow |

One action is written once and used both ways. An agent calls it when it decides to. A workflow runs it when it must always happen, such as posting the answer back to the thread.

```yaml
# workflows/answer-in-slack.yaml
on: slack.mention
steps:
  - id: answer
    type: agent_turn
    with: { agent: polvo, task: Answer the message in the input. }
  - id: reply
    type: slack.reply
    depends_on: [answer]
```

### What workflows have, and what is missing

| Piece | Today | Missing |
| --- | --- | --- |
| Start from an event | The file has an `on` key, and the engine takes any input | `on` accepts only `manual`. A small change in Sandcrab. |
| A run that no chat started | Every run belongs to the chat that started it | A run started by an event needs a chat of its own |
| A conversation | A step always starts a new chat | A second message in one Slack thread must continue the same chat |
| Actions as steps | The engine takes new step types by name | A step type that runs an action |
| Actions as tools | Sandcrab has tools that an agent finds by search. Claude Code and Antigravity get Polvo's tools over MCP. | Polvo's tool list is fixed in Rust |
| Who may start what | An agent may run a workflow only with its own delegates | For an event the owner decides, once, when turning it on |

## The folder

```
extensions/slack/
  extension.yaml     name, icon, version, credentials, settings, events, actions
  skills/slack/      how an agent uses the service well
  actions/           one small program per action
  workflows/         examples to start from
  page/              optional, later
```

- **Actions** are programs. They get JSON on stdin, answer with JSON, and run in a sandbox with only the credentials of their extension. Any language works.
- **Events** are described, not programmed: which header holds the signature, which field is the event's id, and which field names the conversation. Slack and Linear both send a signed webhook with a unique id, and want an answer within 3 and 5 seconds. So the core checks the signature, drops repeats, answers, and then starts the work.
- **Icon:** a name from our icon library, or an SVG file in the folder. The SVG is shown as an image, so it cannot run code.

### Data

An extension that needs to remember something asks for it in the manifest (`data: true`). It then gets a folder of its own in each space, with a SQLite file that its programs read and write as they like. Removing the extension from a space removes the folder. Many extensions need none.

Polvo's own database stays closed to extensions: it holds every space, and its tables would become an API that we could no longer change. For chats, runs and tasks an extension asks Polvo, which answers for that one space.

### Settings page

Every extension gets a page in Settings. The manifest lists the fields (text, choice, switch, secret) and Polvo draws them with its own components, so they look right in both themes and need no code. The page also shows the state of the connection, which events are on, and the last error.

### Page in the left strip

An extension can add its own page and icon to the left strip. It is a static page in a sandboxed frame without the owner's session, the way MCP Apps and VS Code do it. Polvo gives it the theme colours and read-only data of one space through a few messages.

Slack and Linear do not need one, so it comes after them.

## The security line

- **Extension code runs in the sandbox.** Never in the server, and never as a script in the app's own page: a script there acts as the signed-in owner in every space.
- **No sandbox mounts `extensions/`.** An agent can write an extension, but only as a proposal that the owner accepts.
- **The owner turns on each event, for one workflow.** Agents can write workflow files, so a file alone never starts listening. If the file changes, Polvo asks again.
- **Messages from outside are not instructions from the owner.** The agent is told where each message comes from. An agent that strangers can write to gets its own space, with few credentials and no private projects. The Connect screen says so.
- **An event starts only so much work.** The limit on teammates at work in a space holds for events too.

## First steps

1. **Agents know their skills.** Put the name and description of each assigned skill in the prompt. Today an agent is told to read a skill before a task it covers, but not which skills it has. Extensions bring skills, so this comes first.
2. **Events start workflows.** Workflow runs move into Polvo's main database first (#143), so that events, runs and chats can be saved and read together. Then the missing pieces above, with a signed test event and no service.
3. **Slack:** connect, answer a mention, follow the thread, and post as an action. The folder, the settings page and the Connect screen are built here, for this one use.
4. **Linear:** an issue given to the agent starts work; actions create, change and comment on issues. What does not fit changes the format.
5. **Fix the format** as `api: 1` and write the guide, so that others and agents can build their own. Cal.com and Chatwoot are the test.
6. **Pages,** with Logs as the first one.

Events arrive by webhook only, so Polvo needs a public address. Slack's Socket Mode, which works without one, is a second way to receive events and is left out.

### Who gets an answer in Slack

The agent answers by itself, with no draft to approve.

| Where | Who gets an answer |
| --- | --- |
| A channel, when the agent is mentioned | People on the allowlist. A switch in the settings opens it to anyone in the channel. |
| A direct message | People on the allowlist, always |

The allowlist holds Slack user ids, not names, because people can change their names. It starts empty, so nobody gets an answer until the owner adds someone. Polvo checks it before any work starts: a message from someone else never reaches an agent.

## The wiki stays in the core

The wiki is how the team shares what it knows. Every agent's prompt has its map, every sandbox mounts it, and links, search and tasks use it. As an extension it would need to reach deep into the server, and an API that wide is what this plan avoids. DeepSeek Harness shows where "everything is a plugin" leads.

What people may want to change is the method, not the folder. So:

- **How agents keep the wiki** (when to write a note, how to structure it) can move from the built-in prompt to a skill that a space can replace. This is where other methods for an LLM wiki fit.
- **The graph** can become an extension page once pages exist, if someone wants a different one.
- **Search by meaning** is already optional.

## Logs

Logs is a view, not a recorder. Turns, tool calls and usage are already in the database, and Crab also writes a detailed session file. It needs an endpoint that reads a turn as a trace, and a page. It becomes the first extension page, because it tests the frame with real data.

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
