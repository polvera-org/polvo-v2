# Extensions

Issue #19. What people could add to Polvo, how other tools do it, and what to build first. This is a plan: nothing here is built yet.

## Decision

**Do not build a plugin system now.** An extension is files that Polvo already reads: a skill, an agent, a workflow, a credential, or a program in the space's home folder. They cover every need we have evidence for, except one: a new page in the app. Only one page wants that today, Logs, and it is better as a built-in page that is off by default.

When a second page needs to come from outside the core, build the page slot described below. Nothing in this plan has to be undone for it.

## The seams today

| Seam | How to add one today | State |
| --- | --- | --- |
| Skills | A folder in `skills/`, named in `agent.yaml`. Agents can write their own. | Open |
| Agents, workflows | Files in `agents/` and `workflows/` | Open |
| Services (an API, a chat tool) | A credential, which becomes a variable in the sandbox, plus a skill that says how to use it | Open |
| Programs | Installed in the space's home folder, on the `PATH` of every agent in the space | Open |
| `space.yaml`, `agent.yaml` | Unknown keys are kept, so a new key needs no migration | Open |
| Agent tools | Rust, `runtime/tools.rs`. They run on the host. | Closed on purpose |
| Model providers | Rust and React, a fixed list | One place each |
| Events of a turn | Rust, `turns.rs`. Every event passes there. | One place |
| Pages in the app | React, `AppDock.tsx` and `SpaceApp.tsx` | Two places, no way to turn a page off |
| Harnesses | Rust and React, about 15 files | Hard-wired |

Harnesses stay hard-wired. Each one needs its own install, sign-in and model list, so a plugin point would hide little of the work.

## What we need it for

| Need | Evidence | Covered by |
| --- | --- | --- |
| Share skills, agents and workflows | v1 shipped them as folders, and they were the part people used | Files, today |
| Connect a service | v1 had plugins for it; v2 replaced the GitHub one with `gh` and a token | Credential and skill, today |
| A heavy helper beside the agents | Wiki search with qmd | `JobSandbox`, one user, no abstraction yet |
| Logs and traces | #18 | **Missing: an endpoint and a page** |
| Schedules, messages from outside, other harnesses, a Builder's own page | None in v2 yet | Decide when someone asks |

v1 had a plugin kernel with six extension points. It served 11 plugins, all our own and all compiled in. No one else ever wrote one.

## How other tools do it

Read in source on 2026-12-23: [pi](https://github.com/earendil-works/pi) at `de096f31c70a`, [DeepSeek Harness](https://github.com/deepseek-ai/deepseek-harness) at `e018ed8b99ec`, [Hermes Agent](https://github.com/NousResearch/hermes-agent) at `7cc97ea7350a`. Claude Code, MCP Apps, OpenCode, VS Code and Obsidian from their docs.

| | An extension is | It runs | What it cost |
| --- | --- | --- | --- |
| pi (terminal) | One TypeScript file | Inside pi, with all rights | About 55 breaking changes in its changelog |
| Pi Roam (pi's web app) | A folder with `plugin.json`; parts found by name | Split between server, worker and page | 45 built-in plugins, 28,000 lines of docs |
| DeepSeek Harness | An npm package with a YAML patch | Inside the server and the main page | More than 300 upgrade guides in about four months; a plugin can override the sandbox settings |
| Hermes Agent | A folder with `plugin.yaml` and Python | Inside the agent and the main page | About 35,800 lines of plugin code; 3,300 catalog entries reviewed by hand |
| Claude Code | A folder; parts found by name | Hooks are separate programs that get JSON on stdin | A large surface, but hooks do not depend on a language |

What repeats:

- **A folder, a small manifest, and parts found by name.** Pi Roam, Hermes and Claude Code all ended there.
- **A trace is a view, not a recorder.** Pi Roam's debug page and the community tracer for DeepSeek Harness both draw what the product already saves.
- **Plugins inside the process are trusted code.** pi puts their behaviour outside its security policy. Hermes writes that a malicious plugin "is not a vulnerability in Hermes Agent itself". For Polvo that would cancel the sandbox.
- **Hooks inside the agent loop work only for a loop you own.** Polvo runs three harnesses and owns one.
- **"Never" does not last.** pi refused MCP, then added it two days before 1.0.

## Logs, the first example

Most of what #18 asked for is already saved:

| Wanted | Saved today |
| --- | --- |
| Turns: agent, chat, start, end, result | Yes, `runs` |
| Which turn started which | Yes, `runs.parent_run_id` |
| Tool calls: input, output, error, times | Yes, `events`; long texts are cut at 4,000 characters |
| Model calls: model, tokens, cost | One row per call on Crab, mostly one per turn on Claude Code and Antigravity |
| Time of each model call, thinking, retries | Only on Crab, in the session files that Sandcrab writes to `sessions/`. Polvo does not read them. |
| The prompt that was sent | No |

So Logs needs no recorder, no hook and no new table. It needs a way to read this, and a page.

Two parts of #18 cannot be met as written:

- "When off, nothing is recorded": the chat needs the tool calls, so they are always saved. The switch hides the page, and the page should say so.
- Model calls as separate spans on Claude Code and Antigravity: they mostly report usage once per turn.

## The security line

- **Extensions run in the sandbox.** Code an agent runs there gets nothing the agent did not have.
- **No outside code in the server or in the app's own page.** A script in the page acts as the signed-in owner: it can write files in every space and attach folders of the computer as projects.
- **The host and the browser never run anything from a folder that a sandbox can write.** Otherwise a bad web page that one agent reads could become code in the owner's session. This is true today because the space root is not mounted, but nothing states it or tests it.

MCP servers for agents wait for the same reason. Sandcrab's MCP client runs in the Polvo process, so on Crab it would ignore a space whose network is off. A credential, a skill and a command line program do the same job in all three harnesses.

## First steps

Each is its own small PR.

1. **Agents know their skills.** Put the name and description of each assigned skill in the prompt. Today an agent is told to read a skill before a task it covers, but not which skills it has. If skills are the extension unit, this matters most.
2. **Read a turn as a trace.** `GET /spaces/{id}/runs` and `/runs/{run_id}`, from `runs`, `events` and `usage_records`. Every version of Logs needs it.
3. **The Logs page**, built in and off by default, with the switch in `space.yaml`. The page list gets its "is this page on" check here, when the first page needs it.
4. **Hold the security line.** Write the third rule above in `docs/architecture.md` with a test on the mounts, and give the app a Content-Security-Policy that allows only its own scripts.

## The page slot, when a second page needs it

An extension becomes a folder, `extensions/<name>/`, that no sandbox mounts:

```
extensions/logs/
  extension.yaml     name, title, icon, version, api: 1
  skills/            optional
  page/index.html    optional, static files
```

The page shows in the left strip in a sandboxed frame without the owner's session, the way MCP Apps and VS Code do it. Polvo gives it the theme colours and read-only data of one space through a few messages. It is off until the owner turns it on, and an agent can only propose one.

The price is a message format to keep stable, and a page that feels less native than the rest of the app. That is why Logs does not start there.

## Not building

- A marketplace, installs from npm, signing or a scanner. Folders and Git are enough until strangers write extensions.
- Hooks in the agent loop, or reloading running code.
- Polvo's own features as plugins.
- OpenTelemetry. The data is already in SQLite.
- Extension points for harnesses and providers.

If something must react to events later, run a program inside the sandbox with the event as JSON on stdin, as Claude Code does.
