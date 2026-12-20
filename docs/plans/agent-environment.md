# Agent environment

Issue #3. The sandbox is the boundary. Inside it the agent has the key, the network and normal tools.

## What we learned from a real Docker sandbox

- Sandcrab blocks `host.docker.internal` in every sandbox with network. So the credential proxy and the Polvo tools of Claude Code and Antigravity cannot work today. A Sandcrab forward (a port inside the sandbox that Polvo answers) does work.
- The `ts-dev` image has Node, pnpm, bun, Python, Git, ripgrep and curl. Only `gh` is missing.
- A home folder mounted from the host survives between turns. The second `npm install` took 0.7 s instead of 19 s.
- The agent's `bash` tool gets the sandbox's environment variables. A process started with `exec` starts with an empty environment, so it needs them passed.
- A new `Sandcrab` per turn works, and starts as fast as a shared one.
- **A project's Git config can run commands on the host.** `core.fsmonitor` and clean filters both run when Polvo calls `git status` in a project. Agents can write that config.

## Decisions

1. **One environment for every harness.** Crab, Claude Code and Antigravity get the same image, mounts, variables, network and tools, built in one place.
2. **The key is an environment variable.** Git and `gh` read the space's token from the environment. Service credentials follow the same rule: each assigned credential is a variable named after its alias. The proxy, its handles and the Git helper script are deleted.
3. **Network on by default.** `network: false` in `space.yaml` turns it off for a space. Claude Code and Antigravity need the network to reach their model, so with it off they say so and do not start.
4. **One home folder per space**, kept in Polvo's data folder and mounted at `/home/sandcrab`. Agents of a space share it, like terminals on one computer. Tools installed there stay. System packages do not: agents are not root.
5. **Mounts are allowed per turn.** The sandbox may mount exactly what the turn mounts. The list built at startup is deleted, so new spaces and projects work without a restart.
6. **Polvo never runs a Git command in a project that reads its working files.** The count of modified files in a project's history goes away. The space's own repository keeps it.
7. **No permission prompts inside the sandbox**, and no time limit on a turn that the owner can cancel.

## Steps

- [x] One environment: image, memory, mounts, variables, network, home, `gh`, prompt. Delete the proxy.
- [x] Polvo tools of Claude Code and Antigravity through a forward.
- [ ] Claude Code and Antigravity: streaming, tool activity, usage, cancel, no prompts.
- [ ] Project Git commands that cannot run the agent's programs.
- [ ] Network switch in the space settings, and credential texts that say what happens.
- [x] Live test without a model: variables, network, home, tools, `gh`, forward.
- [ ] Live test with a model: clone a private repo, install, test, push a branch, open a PR, on Crab and on Claude Code.

## Not here

Projects mounted at their real path, worktrees and live file updates are issue #4.
