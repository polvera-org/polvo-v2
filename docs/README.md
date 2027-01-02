# Polvo documentation

## Use Polvo

- [Install](install.md): install, first run, settings, password, joining a computer as an arm, a VPS, backup, uninstall.
- [How Polvo works](how-it-works.md): what a space holds, what a hub and an arm are, what an agent gets in its sandbox, the wiki, tasks, turns that overlap, limits and recovery.
- [Workflows](workflows/README.md): several steps for teammates as one unit of work, started by an agent, an event or a schedule. [An example](workflows/build-review.yaml).
- [Slack](slack.md): set up the app, post, and answer messages.
- [GitHub](github.md): start work when checks finish, when a review is wanted, or on a comment, and comment on pull requests.
- [Security](../SECURITY.md): what the sandbox protects, and how to report a weakness.

## Change Polvo

- [Contributing](../CONTRIBUTING.md): set-up, checks and pull requests.
- [Working on Polvo](../AGENTS.md): the principles and the rules for code. Coding agents read this first.
- [Architecture](architecture.md): the modules, where code goes, how to add an endpoint, a tool, a migration or a test.
- [Local development and testing](dev/local.md): run from source, the system prompt, migrations, the checks and the live tests.
- [The HTTP and event contract](../contracts/v1/CHANGES.md), with [examples](../contracts/v1/examples).
- [Extensions: the format](extensions.md): how to write one, file by file.
- [Release packaging and CI](release.md).
- [The Sandcrab pin](dev/sandcrab-override.md), and how to build against a local checkout.

## Plans

- [Extensions](plans/extensions.md): why the format is as it is, and what comes next. In progress.

Finished plans and the record of the first build are in [archive/](archive/). They are history: some of it no longer matches the code.
