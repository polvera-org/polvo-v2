# Contributing to Polvo

Thank you for helping. Read [AGENTS.md](AGENTS.md) first: it has the principles and the rules for code, names and migrations. They hold for people and for coding agents.

## Set up

You need Node 22.12 or newer, a current stable Rust, and Git.

```sh
git clone https://github.com/polvera-org/polvo-v2
cd polvo-v2
npm ci
npm run dev:all
```

That starts the server with scripted replies and the web app on [http://localhost:3000](http://localhost:3000). The first time, enter the pairing code that the terminal prints, and choose a password. It needs no Docker and no model account. [Local development](docs/dev/local.md) has the rest: real agent turns, the system prompt, migrations and the live tests.

## Find your way

[Architecture](docs/architecture.md) says which module does what and where new code goes. [The docs index](docs/README.md) lists everything else.

## Before you push

Run the quick checks, and the tests that your change can break:

```sh
cargo fmt --all -- --check
cargo clippy -p polvo --all-targets -- -D warnings
npx tsc --noEmit && npx tsc -p tsconfig.node.json
```

[Verification](docs/dev/local.md#verification) says how to run one test file, and the full gate, `scripts/check.sh`. You do not need the full gate on your computer: GitHub runs it.

If you changed the web app, open the screens you changed in a browser: wide and at phone width, light and dark.

If you changed what the product does, a route or an event, change its doc in the same pull request.

## Pull requests

- Every change reaches `main` through a pull request. Nobody pushes to `main`.
- Open it as a draft while you work. Keep it to one subject.
- The check `linux-x86_64` must pass. It passes when every part of `scripts/check.sh` did, which takes about 7 minutes.
- A maintainer reviews and merges it.

For a larger change, open an issue first and say what you want to build. It saves you work if the answer is a smaller design, or no.

## Bugs and ideas

Open an [issue](https://github.com/polvera-org/polvo-v2/issues). Report a security weakness privately: see [SECURITY.md](SECURITY.md).

## Licence

Polvo is under the [GNU Affero General Public License, version 3](LICENSE) (`AGPL-3.0-only`). What you contribute is under the same licence.
