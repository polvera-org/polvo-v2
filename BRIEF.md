Agentic Workspace


Polvo becomes an agentic workspace

Every space is a git repo (local with the option of syncing to GitHub or other git cloud hosting)

Every space has: docs-wiki, agents, skills, projects (view options, show agents, show skills, show wiki)

Agents folder will be one folder per agent with the contents being the agent itself: SOUL.md MEMORY.md (hub-and-spoke) and agent.yaml (it’s config, who it can delegate to, which skills it has, etc)
 - Agent can see it’s own folder, most stuff gets loaded automatically into it on spawn, but any edits become proposals for the user to approve/reject/steer 
When agents spawn they get a mounted environment with the skills configured to them, and the projects they have access to mounted (work trees?)

Supported harnesses will be Crab (Includes ChatGPT auth and OpenCode Go and API keys like open router), Claude Code, and Antigravity (ACP on both vendored ones) 

Delegation: Spawn only, no agent-as-a-tool

Orchestration: Main agent vs subagents, main agent orchestrates flows, creates plans that are a DAG and orchestrates those to completion, maybe many dags in parallel.

Opinionated Agentic Workspace so you don’t have to worry about the setup, only about your work.


The base for this will be /Users/nicolas/workspace/code/polvera-org/sandcrab - provides sandboxing and has the Crab agent harness (main harness in our product, built into polvo-v2)

The closest UI and experience to target is /Users/nicolas/workspace/code/polvera-org/polvo-bot in terms of the web app alone, the whole backend implementation has it's problems
it's too heavy on the sandboxing, excessively pedantic on the permissions. This new project will be YOLO-BY-DEFAULT

Very important that we loosen the permission requirements, the sandbox and the credential proxy are the only boundaries. Some credentials can live in the sandbox like the provider login if the harness needs it (like agy and maybe claude)
but the user can register credentials and give them to agents (set in agents.yml like any other setting in the agents)
Creating an agent in the settings page becomes just creating a new folder, setting the prompt becomes just updating SOUL.md, updating any setting becomes updating agent.yml

User can do it directly, agents can edit themselves but that becomes a proposal to the user (and the agent is notified of it, that it became a proposal to the user and it can't edit its core files directly except MEMORY.md)

I specially like the design of leftmost strip to switch views entirely, then in the main workspace view a sidebar for agents, middle workspace (with tabs, tab groups, panes and splits and multiplexing, so it can show agents or files) and right sidebar for files.

I really like the polvo-bot UI itself, I just think the project has become too bloated and complicated in terms of the sandbox lifecycle and permission management and it's a micromanagement hell in the code. The agents should be trusted, and we need the whole workspace (polvo-v2) to be simple, minimal, and elegant. Let's TRUST the agents more and try to create a more natural working environment for them.

More importantly, let's reduce the amount of configuration the user has to do. This reduces the freedom a bit but that's part of the proposal, it's an opinionated, already setup workspace that anyone can just take as a base and start using and it will grow with them.
