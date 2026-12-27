# Security

## Report a weakness

Report it privately: on the repository's **Security** tab, choose **Report a vulnerability** ([direct link](https://github.com/polvera-org/polvo-v2/security/advisories/new)). Do not open a public issue or pull request for it.

Say what you found, the version, and how to see it happen.

## Supported version

The latest [release](https://github.com/polvera-org/polvo-v2/releases/latest). Fixes go into the next release; older ones get none.

## What Polvo protects, and what it does not

Polvo is made for one owner who trusts their agents with the work they give them.

- **The sandbox is the boundary.** Each turn of an agent runs in a Docker container that holds the folders of that turn and nothing else of the computer.
- **Inside the sandbox nothing is policed.** The agent runs any command, uses the network, and can read and send the secrets of the accounts you gave it. Polvo asks for no permission per command. Give an agent only the accounts and projects that you trust it with.
- **The server listens on 127.0.0.1 only.** One owner signs in with a password. To reach it from elsewhere, put a reverse proxy with HTTPS in front of it.
- **Docker is as good as root.** The user that runs Polvo can run Docker. On a server, treat everything on it as readable by the agents, and keep nothing else of value there.
- **Text from outside is not the owner's.** A message that arrives through an extension, such as Slack, is marked as from outside, and its chat cannot delegate, start a workflow, run an action or create an agent. An agent that strangers can write to can still be talked into anything it is able to do, so give it a space of its own.
- **A page that an agent wrote is not the app.** An `.html` file opens with its scripts off: Polvo keeps only elements and attributes it knows to be harmless, so opening it reaches nobody, and a link asks before it opens. When you run its scripts, it gets another frame, without your session. A page that runs can send out what you type in it, and can take the keyboard while you type elsewhere in Polvo. No browser rule stops that, so [run only a page you trust, and stop it before you type a secret](docs/how-it-works.md#pages-of-html).

The details are in [how Polvo works](docs/how-it-works.md#the-sandbox-of-an-agent), [Run on a VPS](docs/install.md#run-on-a-vps) and [the sandbox of a turn](docs/architecture.md#the-sandbox-of-a-turn).
