# Install Polvo

Polvo ships as one binary that serves the React app on loopback. There is no separate Node service in production.

Supported release targets:

- macOS Apple Silicon (`macos-aarch64`)
- Linux x86_64 (`linux-x86_64`)
- Linux aarch64 (`linux-aarch64`)

Intel Mac builds are not part of the current release matrix.

## Prerequisites

- macOS 13+ or a current Linux distribution with glibc
- For live agent work: Docker, the Sandcrab `crabd` binary, and the `sandcrab/base:0.1.0` template
- A model account in Settings → Credentials, or `SUBQ_API_KEY` in the environment

Scripted mode (`--runtime scripted`) can pair, create spaces, and exercise the workspace without Docker or a model account.

## Install from a release tarball

Download the tarball for your platform from the GitHub Release, then:

```sh
tar -xzf polvo-0.1.0-macos-aarch64.tar.gz
cd polvo-0.1.0-macos-aarch64
./install.sh
```

The default install prefix is `~/.local`. Override it with `PREFIX=/usr/local ./install.sh` if you want a system-wide binary.

Start the server:

```sh
polvo serve --runtime live --port 4141
```

Open [http://127.0.0.1:4141](http://127.0.0.1:4141) and enter the pairing code printed by the server.

## Data locations

The server prints its data directory on startup.

| Platform | Default data directory |
| --- | --- |
| macOS | `~/Library/Application Support/org.polvera.Polvo` |
| Linux | `${XDG_DATA_HOME:-~/.local/share}/polvo` |

That directory holds SQLite, encrypted secrets, OAuth homes, vendor payloads, and work copies. Spaces themselves are ordinary Git folders wherever you created them.

Pass `--data-dir` to keep operational state somewhere else.

## First run

1. Start `polvo serve --runtime live --port 4141`.
2. Pair the browser with the one-time code.
3. Create or open a space folder.
4. Connect a model account, or continue and add one later.
5. Chat in Workspace. Attach a project folder from Settings if the agent should edit real files.

Live Crab also needs Docker running and `crabd` available at `SANDCRAB_CRABD` or `~/.sandcrab/dist/current/crabd`.

## Restart and reconnect

Stop the server with Ctrl+C and start the same command again. Pairing is stored in the data directory, so a previously paired browser can reconnect. Interrupted runs stay interrupted and need an explicit retry.

## Uninstall

```sh
./uninstall.sh
```

Uninstall removes the `polvo` binary only. It does not delete spaces, attached projects, or the data directory. Remove those yourself if you want a full wipe.

To revoke credentials without uninstalling, disconnect the account in Settings → Credentials or remove a Space Git PAT. Also revoke any token that was already used inside a guest.

## What travels with a clone

A Git clone of a space carries agents, memory, skills, wiki notes, logical project references, and space history. It does not carry chats, usage, proposals, secrets, pane layouts, wiki indexes, absolute project paths, or profile links. Re-attach project folders and reconnect credentials on the new machine.

## Build from source

```sh
npm ci
npm run build
cargo build --release -p polvo
./target/release/polvo serve --runtime live --port 4141
```

See [local development](dev/local.md) for the contributor workflow and [release packaging](release.md) for CI artifacts.
