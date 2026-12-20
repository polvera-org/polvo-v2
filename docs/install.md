# Install Polvo

Polvo ships as one binary that serves the React app on loopback. There is no separate Node service in production.

Supported release targets:

- macOS Apple Silicon (`macos-aarch64`)
- Linux x86_64 (`linux-x86_64`)

Intel Mac and Linux aarch64 builds are not part of the current release matrix.

## Prerequisites

- macOS 13+ on Apple Silicon, or a current Linux x86_64 distribution with glibc
- For live agent work: Docker, the Sandcrab `crabd` binary, and the `sandcrab/ts-dev:0.1.0` template
- A model account in Settings → Credentials, or `SUBQ_API_KEY` in the environment

The server starts in live mode by default. Pairing, spaces, and files still work if Docker or `crabd` is missing; live turns need those tools. Use `--runtime scripted` for deterministic replies without Docker or a model account.

## Install with curl

```sh
curl -fsSL https://github.com/polvera-org/polvo-v2/releases/latest/download/install.sh | sh
```

The installer detects macOS Apple Silicon or Linux x86_64, downloads the matching binary, and installs it to `~/.local/bin`. Override the prefix with `PREFIX=/usr/local`. If the GitHub repository or release is private, set `GITHUB_TOKEN` first.

The installer is interactive. On Linux it offers to install a systemd user service. On macOS it offers to install a LaunchAgent so Polvo starts at login. The service runs `polvo --no-open`.

Then start Polvo:

```sh
polvo
```

That starts the server on [http://127.0.0.1:4141](http://127.0.0.1:4141) and opens that address in your browser. Enter the pairing code printed by the server.

## Data locations

The server prints its data directory on startup.

| Platform | Default data directory |
| --- | --- |
| macOS | `~/Library/Application Support/org.polvera.Polvo` |
| Linux | `${XDG_DATA_HOME:-~/.local/share}/polvo` |

That directory holds SQLite, encrypted secrets, OAuth homes, vendor payloads, and work copies. `homes/` has the home folder that the agents of a space share, and `tools/` has `gh`. Spaces themselves are ordinary Git folders wherever you created them.

Pass `--data-dir` to keep operational state somewhere else.

## First run

1. Run `polvo`.
2. Pair the browser with the one-time code.
3. Create or open a space folder.
4. Connect a model account, or continue and add one later.
5. Chat in Workspace. Attach a project folder from Settings if the agent should edit real files.

Live Crab also needs Docker running and `crabd` available at `SANDCRAB_CRABD` or `~/.sandcrab/dist/current/crabd`.

## Restart and reconnect

Stop the server with Ctrl+C and run `polvo` again. Pairing is stored in the data directory, so a previously paired browser can reconnect. Interrupted runs stay interrupted and need an explicit retry.

If you installed the autostart service, stop it with `launchctl bootout gui/$(id -u)/org.polvera.Polvo` on macOS or `systemctl --user stop polvo` on Linux.

## Uninstall

From an extracted release tarball:

```sh
./uninstall.sh
```

Uninstall removes the `polvo` binary and any login autostart service. It does not delete spaces, attached projects, or the data directory. Remove those yourself if you want a full wipe.

To revoke credentials without uninstalling, disconnect the account in Settings → Credentials or disconnect the Git account in Settings → Space. Also revoke any token that was already used inside a guest.

## What travels with a clone

A Git clone of a space carries agents, memory, skills, wiki notes, logical project references, and space history. It does not carry chats, usage, proposals, secrets, pane layouts, wiki indexes, absolute project paths, or profile links. Re-attach project folders and reconnect credentials on the new machine.

## Build from source

```sh
npm ci
npm run build
cargo build --release -p polvo
./target/release/polvo
```

See [local development](dev/local.md) for the contributor workflow and [release packaging](release.md) for CI artifacts.
