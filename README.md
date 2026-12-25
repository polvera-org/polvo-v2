<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="docs/assets/polvo.svg#still">
    <img src="docs/assets/polvo.svg" width="480" alt="Polvo hands work to Mila the rabbit, Pixel the star and Pena the speech bubble">
  </picture>
</p>

<h1 align="center">Polvo</h1>

<p align="center">One request. A whole team of AI agents on it, on your own computer or server.</p>

<p align="center">
  <a href="https://github.com/polvera-org/polvo-v2/actions/workflows/ci.yml"><img src="https://github.com/polvera-org/polvo-v2/actions/workflows/ci.yml/badge.svg?branch=main" alt="CI"></a>
  <a href="https://github.com/polvera-org/polvo-v2/releases/latest"><img src="https://img.shields.io/github/v/release/polvera-org/polvo-v2" alt="Latest release"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-AGPL--3.0--only-blue" alt="License: AGPL-3.0-only"></a>
</p>

Polvo is a workspace you share with a team of AI agents. You talk to a main agent. It does the work itself or hands parts to teammates, each with its own personality, skills and model. What they make lands as real files in your folders.

- **Your folders, not copies.** Attach a project and the agents work right there. The files are on your disk, in formats any app can open.
- **Free to work, inside clear limits.** Agents run in a sandbox that holds only the folders you gave them. In there they do not ask you about every step.
- **Your accounts and your data.** Bring the AI account you already have. Chats, notes and keys stay on the machine that runs Polvo; the model provider you connect gets the text an agent works with.
- **Everything about the team is a file.** Agents, skills and notes are plain text in a Git repository. When an agent wants to change its own personality or settings, you accept or reject it.

Polvo means octopus in Portuguese. Many arms, one mind.

## Install

You need a Mac with Apple Silicon or Linux on x86_64 (Ubuntu 24.04, Debian 13 or newer), [Docker](https://docs.docker.com/get-docker/), and an AI account: ChatGPT, Claude Code, Antigravity, or a key from OpenRouter, Anthropic, OpenCode Go or SubQ.

```sh
# 1. Sandcrab, which runs the agents' sandboxes. Building its image can take 20 minutes.
curl -fsSL https://raw.githubusercontent.com/polvera-org/sandcrab/main/scripts/install.sh | sh
~/.sandcrab/dist/current/templates/build.sh base ts-dev general

# 2. Polvo
curl -fsSL https://github.com/polvera-org/polvo-v2/releases/latest/download/install.sh | sh
polvo
```

Polvo opens in your browser and walks you through the rest: a password, a folder to work in, your main agent and your AI account. The [install guide](docs/install.md) covers settings, updates, backups and removal.

**On a server.** Put Polvo on a VPS behind HTTPS, and the same workspace opens on your phone as an app. [Run on a VPS](docs/install.md#run-on-a-vps) has the steps.

## What you can do with it

- **Hand off work.** The main agent starts teammates in chats of their own and brings their results back. You can open any of those chats and join in.
- **Plan and track.** Tasks live on a board, and each one is a folder of files. A task's plan shows as a graph that fills in as steps get done.
- **Build up knowledge.** Agents and you write notes in a wiki of linked pages, and agents search it when they work.
- **Teach once.** A skill is a folder of instructions. Write it once and give it to any agent.
- **Repeat work.** A [workflow](docs/workflows/README.md) runs several steps across the team, when you ask, on a schedule or when something happens.
- **Connect other tools.** Extensions add actions and events. [Slack](docs/slack.md) comes with Polvo.

## How it works

```mermaid
flowchart TD
  you(["You<br/>in a browser or on your phone"]) <--> polvo["Polvo<br/>on your computer or server"]
  polvo --> main["Main agent<br/>in a sandbox"]
  polvo --> mate1["Teammate<br/>in a sandbox"]
  polvo --> mate2["Teammate<br/>in a sandbox"]
  main <--> files[("Your folders<br/>projects, wiki, skills")]
  mate1 <--> files
  mate2 <--> files
  classDef sandbox stroke-dasharray: 5 4
  class main,mate1,mate2 sandbox
```

Polvo is one Rust program with the React app inside. For each turn of an agent it starts a sandbox, a Docker container run by [Sandcrab](https://github.com/polvera-org/sandcrab), and mounts only the folders that agent may use. When an agent needs a teammate, it asks Polvo, which starts the teammate in a sandbox of its own. The agents run on Crab, Claude Code or Antigravity, with the AI account you connected.

**The sandbox is the boundary.** Inside it, an agent has the network and the keys of the accounts you gave it. Give each one only what its job needs. You can turn the network off for a whole space; agents on Claude Code and Antigravity need it on.

[How Polvo works](docs/how-it-works.md) has the details, and [architecture](docs/architecture.md) is the map of the code.

## Contribute

```sh
npm ci
npm run dev:all
```

That runs Polvo from source on [localhost:3000](http://localhost:3000) with scripted replies, so you need neither Docker nor an AI account. [CONTRIBUTING.md](CONTRIBUTING.md) says how to send a change, and the [documentation index](docs/README.md) lists everything else. Coding agents start at [AGENTS.md](AGENTS.md).

Found a security problem? Report it privately, as [SECURITY.md](SECURITY.md) says.

## License

Polvo is free software under the [GNU Affero General Public License, version 3](LICENSE) (`AGPL-3.0-only`). You may use, change, host and sell it. If you give Polvo to others, or let them use a changed version over a network, you must offer them its source under the same license.

The characters in `apps/web/src/character`, the favicon and the picture above come from `polvo-bot`, under the same license.
