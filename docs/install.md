# Install Polvo

Polvo ships as one binary that serves the React app on loopback. There is no separate Node service in production.

Supported release targets:

- macOS Apple Silicon (`macos-aarch64`)
- Linux x86_64 (`linux-x86_64`)

Intel Mac and Linux aarch64 builds are not part of the current release matrix.

## Prerequisites

- macOS 13+ on Apple Silicon, or a current Linux x86_64 distribution with glibc
- For live agent work: Docker, the Sandcrab `crabd` binary, and the `sandcrab/general:0.1.0` template. The two commands of step 4 of [Run on a VPS](#run-on-a-vps) install both, on macOS too.
- A model account in Settings → Credentials, or [`SUBQ_API_KEY`](#settings)

The server starts in live mode by default. Sign-in, spaces, and files still work if Docker or `crabd` is missing; live turns need those tools. Use `--runtime scripted` for deterministic replies without Docker or a model account.

## Install with curl

```sh
curl -fsSL https://github.com/polvera-org/polvo-v2/releases/latest/download/install.sh | sh
```

The installer detects macOS Apple Silicon or Linux x86_64, downloads the matching binary, and installs it to `~/.local/bin`. Override the prefix with `PREFIX=/usr/local`.

The installer is interactive. On Linux it offers to install a systemd user service. On macOS it offers to install a LaunchAgent so Polvo starts at login. The service runs `polvo --no-open`.

Then start Polvo:

```sh
polvo
```

That starts the server on [http://127.0.0.1:4141](http://127.0.0.1:4141) and opens it in your browser. The first time, it opens a link that carries a one-time pairing code, so you only choose a password. Later, sign in with the password.

## Settings

`polvo --help` lists every setting of the server. Most have an environment variable too. To keep one, put a line in a file named `.env` in the data directory, and restart Polvo:

```sh
# Linux: ~/.local/share/polvo/.env
# macOS: ~/Library/Application Support/org.polvera.Polvo/.env
POLVO_CLAUDE_COMMAND_LIMIT_MINUTES=60
```

A flag wins over the environment, and the environment wins over the file. Polvo reads no other `.env` file, because agents can write in your projects. The file can hold a key, so let only your user read it: `chmod 600`.

Each turn of an agent runs in a sandbox that can use up to 3 CPUs and 4 GB of memory. Two variables change that:

```sh
POLVO_SANDBOX_CPUS=6
POLVO_SANDBOX_MEMORY_GB=8
```

They are limits for one sandbox, and nothing is set aside. Several agents can work at once and share the computer. At the CPU limit work gets slower; at the memory limit programs in the sandbox are killed, so all sandboxes together should fit in the memory. Docker does not start a sandbox with more CPUs than it has: on a computer with 2, set `POLVO_SANDBOX_CPUS=2`.

## Password

The data directory keeps only a hash of the password, in `password-hash`. Settings → Account changes the password and signs every other browser out. Each wrong password makes the next try wait: a quarter second after the first, twice as long after each next one, up to a minute. Everyone shares one wait, so someone guessing also makes you wait. A refused code of `polvo arm` counts as a wrong password. Browsers that are signed in are not affected. To end the wait, run `polvo reset-sign-in-wait` on the computer that runs Polvo, then sign in at once. Polvo keeps running. The first-run setup does not wait.

To open Polvo like an app, install it from the browser: the install button in the address bar in Chrome or Edge, "Add to Dock" or "Add to Home Screen" in the share menu in Safari. It still needs the server. It works on localhost and over HTTPS.

If you forget the password, stop Polvo, run `polvo reset-password`, and start it again. That signs every browser out and prints a new pairing code. Pass `--data-dir` to both commands if you use one.

Settings → Account also keeps your name, in `profile.json` in the data directory. Your agents see it.

Scripts can skip the password: send `Authorization: Bearer <key>` with the key in `install.key` in the data directory.

## Data locations

The server prints its data directory on startup.

| Platform | Default data directory |
| --- | --- |
| macOS | `~/Library/Application Support/org.polvera.Polvo` |
| Linux | `${XDG_DATA_HOME:-~/.local/share}/polvo` |

That directory holds SQLite, encrypted secrets, OAuth homes, vendor payloads, and work copies. `homes/` has the home folder that the agents of a space share, and `tools/` has `gh`. Spaces themselves are ordinary Git folders wherever you created them.

Pass `--data-dir` to keep operational state somewhere else.

## First run

1. Run `polvo`. It prints `Open this link to set your password: http://127.0.0.1:4141/#code=…` and opens that link. The installer prints the same link when it starts the service. The code after `#` never reaches the server's logs.
2. Choose a password. If you open the address without the link, the page asks for the code too: the server printed it, and it is in the file `pairing-code` in the data directory until a password is set.
3. Choose where Polvo works. A new space goes in `~/Polvo/<name>` unless you pick another folder. Existing folder opens a space, or makes a folder you have into one: Polvo adds `space.yaml`, `agents`, `skills`, `wiki` and `projects`, and starts Git there. A folder browser picks both, so no path is typed.
4. Meet the main agent. Its name, look and personality are filled in; Continue keeps them.
5. Connect a model: ChatGPT, OpenRouter, SubQ, OpenCode Go, Anthropic, Claude Code or Antigravity. Polvo points the main agent at it. It sends an API or ChatGPT account one short request to check that it answers; a Claude Code or Antigravity login is checked by its first reply. Skip the step to do it later: the first account you connect in Settings → Credentials becomes the main agent's.
6. Optionally attach a project folder; the main agent gets it unless you choose otherwise. Add a Git account later in Settings → Space.
7. The empty chat suggests a first message. If you skipped the model, the chat says so and links to Settings → Credentials.

Live Crab also needs Docker running and `crabd` available at `SANDCRAB_CRABD`, `$SANDCRAB_HOME/dist/current/crabd` or `~/.sandcrab/dist/current/crabd`.

## Restart and reconnect

Stop the server with Ctrl+C and run `polvo` again. A browser stays signed in for 30 days, across restarts. Interrupted runs stay interrupted and need an explicit retry.

If you installed the autostart service, stop it with `launchctl bootout gui/$(id -u)/org.polvera.Polvo` on macOS or `systemctl --user stop polvo` on Linux.

## Join a computer as an arm

A hub is the Polvo that holds your spaces, your chats and the database, and runs the agents' turns. An arm is another computer of yours that joined that hub with `polvo arm`, so that the hub can later use it to build and check.

**What an arm does today.** It joins, it shows its state on the hub, it connects again by itself, and you can [clone a space, pull it and push to it](#a-space-on-an-arm) there. It also starts Sandcrab, when that is installed, so that agents can open workbenches there: sandboxes to build and check in. Agents reach them with `ssh` and `rsync` ([how](how-it-works.md#hub-and-arms)), if `id -u` says 1000 for the user that runs the hub.

An arm is the same `polvo` binary. It has no spaces, no login and no database of its own, and needs no model account. Without Docker and Sandcrab it does everything but run sandboxes. One computer can be an arm of one hub. It can also run a Polvo of its own beside the arm: the two have names and data folders of their own.

An arm runs on a Mac with Apple Silicon or on Linux x86_64; there is no Polvo for Linux aarch64. On Linux x86_64 the installer sets an arm up as on a Mac: it installs the binary, writes `polvo-arm.service` and turns it on. The service ran under a real systemd only on a computer of GitHub, and [not yet from a login](#not-yet-tried).

### What the hub needs

- **An HTTPS address that the arm can reach.** `polvo arm` sends its code and its token over `https://` only, and takes `http://` only for a hub on the same computer. [Run on a VPS](#run-on-a-vps) sets one up; Polvo knows its address from `POLVO_PUBLIC_URL` or `--public-url`.
- **A proxy that carries a WebSocket and does not end a quiet one.** The arm keeps one WebSocket open to the hub and sends a ping every 15 seconds, which the hub answers. A proxy that ends a connection after fewer than 15 quiet seconds makes the arm go offline and come back, again and again.

Caddy needs no setting for this. The file of step 6 of [Run on a VPS](#run-on-a-vps) is enough:

```
polvo.example.com {
    reverse_proxy 127.0.0.1:4141
}
```

When Caddy loads a changed configuration it ends the connections that are open, and the arm connects again by itself.

### Join

Arms need Polvo 0.2.2 or later, the same release on the hub and the arm: when the command of step 3 answers `unrecognized subcommand 'arm'`, the release is too old for arms.

The arm's program is kept running by a login service. Joining needs a code that you type once, so join by hand first:

1. On the new computer, install Polvo with the [curl command](#install-with-curl). Answer no to Polvo's own service, unless this computer also serves a Polvo.
2. On the hub, open Polvo at its HTTPS address, go to Settings → Arms and choose **Add an arm**. The page shows a command with a code. The code works for one computer, for ten minutes, and is shown only once.
3. Run that command on the new computer, with `~/.local/bin/` in front, where the installer put Polvo:

   ```sh
   ~/.local/bin/polvo arm --hub https://polvo.example.com --code <code>
   ```

   The arm is called after the computer; `--name <name>` gives it another name. Leave out `--data-dir`: the service reads the default folder.
4. It says `Joined`, and then `Connected to the hub`. Press Ctrl+C.

   On a Mac it may also say that it does not find `mke2fs`, even after `brew install e2fsprogs`: Homebrew keeps that program out of the `PATH` of your Terminal. The service of the next step looks in Homebrew's folder.
5. Turn the service on:

   ```sh
   curl -fsSL https://github.com/polvera-org/polvo-v2/releases/latest/download/install.sh | POLVO_INSTALL_ARM_SERVICE=1 sh
   ```

   With the variable, the installer asks nothing: it does not offer Polvo's own service, and leaves one that is there as it is. Without the variable, it asks about Polvo's service first. Answer no, or it starts a Polvo server on the arm. Then it asks about the arm's, on a computer that has joined.
6. Check on the hub: Settings → Arms shows the arm as **Online**.

A code that the hub refuses counts as a [wrong password](#password). To join again, for example after the arm was removed, stop the service, then do steps 2 to 5 with a new code. A computer that is still in the list keeps its place when it joins again. One that was removed comes back as a new arm, at the end of the list.

### Online, offline, needs an update

Settings → Arms lists the arms of the hub, the same in every space, each with one of three states:

| State | What it means |
| --- | --- |
| **Online** | The arm's connection to the hub is open. The row also says **Ready for workbenches**, or [what is missing](#sandboxes-on-an-arm). An arm that is ready lists its workbenches, of every space, and **Remove** ends one with its files. |
| **Offline** | It is not. When the arm's program stops, the hub shows this at once; when the network is cut, 30 seconds after the last ping. The arm tries again after 2 seconds, then waits twice as long after each failed try, up to a minute. So after a restart of the hub or a break in the network it comes back without you. |
| **Needs an update** | The arm runs another version of Polvo than the hub, and the hub refuses it. The row names both versions, and has **Update** when the arm can do it itself. See [Update](#update-the-hub-and-its-arms-together). |

### The arm's service

The service runs `polvo arm` as you: a LaunchAgent on macOS, a systemd user service on Linux. It reads the address and the token where the join put them: `hub.json` in `~/Library/Application Support/org.polvera.Polvo-Arm` on macOS or `~/.local/share/polvo-arm` on Linux, in a folder that only your user can open. It starts when you log in. On macOS its file also gives a `PATH`, since Sandcrab runs `mke2fs` and `docker` by name: the system's folders, then Homebrew's in `/opt/homebrew`, `/usr/local/bin`, `~/.docker/bin` (Docker Desktop) and `~/.orbstack/bin` (OrbStack). A service that Polvo 0.2.4 or older installed [has none yet](#update-the-hub-and-its-arms-together). On Linux it stops when your last session ends, unless you run `loginctl enable-linger`.

| | macOS | Linux |
| --- | --- | --- |
| Service file | `~/Library/LaunchAgents/org.polvera.Polvo.Arm.plist` | `~/.config/systemd/user/polvo-arm.service` |
| Log | `~/Library/Logs/Polvo/polvo-arm.log` | `journalctl --user -u polvo-arm` |
| Stop | `launchctl bootout gui/$(id -u)/org.polvera.Polvo.Arm` | `systemctl --user stop polvo-arm` |
| Start again | `launchctl bootstrap gui/$(id -u) ~/Library/LaunchAgents/org.polvera.Polvo.Arm.plist` | `systemctl --user start polvo-arm` |

**When it stops for good.** `polvo arm` exits with code 78 when another start cannot help: the computer has not joined, the arm was removed on the hub, or the same arm connected a second time. The log says which, and the service does not start it again. It tries once more at your next login, and stops the same way. On Linux, the unit names that exit code. launchd cannot, so on macOS the LaunchAgent runs `polvo arm` through a line of `sh` that reports 78 as success, and launchd restarts it only after a failure.

**When it starts again.** After any other exit code the service starts it again. `polvo arm` ends with 75 for that when it has [updated itself](#update-the-hub-and-its-arms-together): the service then starts the new version. Both service files set `POLVO_ARM_SERVICE=1`, by which the arm knows that it is run so.

**Do not run `polvo arm` by hand while the service is on.** The hub takes the new connection in place of the service's, and the service stops until your next login. To start it again, press Ctrl+C in the terminal, then run `launchctl kickstart gui/$(id -u)/org.polvera.Polvo.Arm` on macOS or `systemctl --user start polvo-arm` on Linux.

### Sandboxes on an arm

`polvo arm` runs Sandcrab's server inside itself, with Docker on Linux and libkrun on macOS. It finds Sandcrab where a hub does: in `~/.sandcrab`, or at `SANDCRAB_HOME` and `SANDCRAB_CRABD`. If you set `SANDCRAB_HOME` for the arm, set it to the same folder in the shell where you build the image, or the arm does not find what you built. When it starts, it says `Sandcrab is ready`, or in one sentence what is missing. Settings → Arms shows the same on the hub while the arm is online:

```
This computer cannot run sandboxes: Sandcrab is not installed. The arm looks again when it starts.
```

It says ready only when it also found the `general` image and, on a Mac, `mke2fs` ([what ready does not cover](#when-the-row-is-ready-and-a-workbench-does-not-open)). It looks once, when it starts.

An arm that is not ready stays online, and Git works. A workbench is one of these sandboxes: an agent opens it by name, to build and check there ([what a workbench is](how-it-works.md#workbenches)). Before you set an arm up for workbenches, read [what a workbench reaches](#what-a-workbench-reaches).

The hub needs no setting. It must run as the user with id 1000 (`id -u`), or agents cannot `ssh` into a workbench ([limits](#limits-of-a-workbench)). A hub on a Mac does not: read that limit before you set an arm up for it.

#### Set up a Linux arm

Do this on the arm. It needs Linux x86_64 with glibc 2.39 or newer (Ubuntu 24.04, Debian 13).

1. Install Docker Engine 28.0.0 or newer. With an older one, other machines on the same network segment can reach the port of a sandbox that is [described below](#what-the-hub-can-do-there).
2. Let the user that runs the arm use Docker: `sudo usermod -aG docker "$USER"`, then restart the computer, so that the arm's service gets the group. That user needs no root and may have any user id. Whoever is in the `docker` group is as good as root on this computer.
3. As that user, install Sandcrab and build the `general` image. The build can take 20 minutes:

   ```sh
   curl -fsSL https://raw.githubusercontent.com/polvera-org/sandcrab/main/scripts/install.sh | sh
   ~/.sandcrab/dist/current/templates/build.sh base ts-dev general
   ```

4. Start the arm again: `systemctl --user stop polvo-arm`, then `systemctl --user start polvo-arm`.

Then Settings → Arms on the hub shows **Ready for workbenches** in the arm's row.

#### Set up a Mac

These steps are by hand, and need macOS 15 or newer. A script ran the commands of steps 2 and 3 on a new Mac; [nobody has followed the steps as they stand](#not-yet-tried).

1. Install [Docker Desktop](https://www.docker.com/products/docker-desktop/) and [Homebrew](https://brew.sh). Start Docker, and keep it running until step 3 is done: it builds the image, and the first sandbox makes its disk from it. Workbenches run on libkrun, not in Docker.
2. Install what makes the disks of the sandboxes (`e2fsprogs`) and what libkrun loads (`molten-vk` and `libepoxy`), and put the first on the `PATH` of this Terminal. Step 3 also uses Apple's Command Line Tools, which the install of Homebrew brings.

   ```sh
   brew install e2fsprogs molten-vk libepoxy
   export PATH="$(brew --prefix e2fsprogs)/sbin:$PATH"
   ```

3. In the same Terminal, install Sandcrab, build the image, download Sandcrab's copy of libkrun, and start one sandbox. That checks that libkrun starts it, and makes the disk from the image that every workbench uses:

   ```sh
   curl -fsSL https://raw.githubusercontent.com/polvera-org/sandcrab/main/scripts/install.sh | sh
   cd ~/.sandcrab/dist/current
   templates/build.sh base ts-dev general
   ~/.local/bin/sandcrab libkrun install
   ~/.local/bin/sandcrab --backend libkrun run -t general -- true
   ```
4. Start the arm again, so that it looks again:

   ```sh
   launchctl bootout gui/$(id -u)/org.polvera.Polvo.Arm
   launchctl bootstrap gui/$(id -u) ~/Library/LaunchAgents/org.polvera.Polvo.Arm.plist
   ```

   If Polvo 0.2.4 or older installed the arm's service, do [step 5 of Join](#join) instead: the service gets [a new file](#update-the-hub-and-its-arms-together) and starts again.

Then Settings → Arms on the hub should show **Ready for workbenches** in the arm's row.

#### When the row is ready and a workbench does not open

**Ready for workbenches** says what the arm found when it started: Sandcrab runs, the `general` image was built there and, on a Mac, `mke2fs` runs. When one of these is missing, the row says which and what to do. Then start the arm again.

It does not cover these, and `open_workbench` or `ssh` then fails:

- **Docker stopped later, on a Linux arm.** The row still says ready until the arm starts again. Start Docker.
- **The image is too old.** One built with Sandcrab 0.5.4 or older has no SSH server. The row says ready all the same, and `open_workbench` says that the image is too old and leaves no workbench behind. On an arm set up before 0.5.5, run the `install.sh` line and then the `build.sh` line of your setup above again, then start the arm again: the old release builds the old image.
- **The image has no disk yet, on a Mac.** Step 3 makes it. After a new build of the image or an update of Sandcrab, the next workbench makes a new one. Docker must run for that, and its `docker` command must be in a folder of [the service's `PATH`](#the-arms-service): `command -v docker` in Terminal shows where it is.

#### What a workbench reaches

**A workbench has the network, and on a Linux arm that is more than the internet.** A test on a Linux computer with Docker showed that from a workbench:

- **Other containers on Docker's default network are reached.** Those are your own, and the other workbenches on the arm, **of any space**.
- **Every service of the computer that listens beyond `127.0.0.1` is reached,** such as one on `0.0.0.0`.
- A service that listens on `127.0.0.1` only is refused.
- `169.254.0.0/16`, where cloud computers hand out their credentials, is refused.

The test did not try the other devices of your local network. Nothing in Docker's default network keeps a workbench from them, so count them as reached.

Nothing in a workbench listens by itself. But when a program there opens a port, on anything but its `127.0.0.1`, the arm itself and every container on Docker's default network can connect to it, the other workbenches of any space among them.

Lend a Linux computer only if the agents of your hub may reach all of this. On a Mac, a workbench reached the internet. The metadata address did not answer, and of the few ports tried on its gateway only DNS did. The router of the local network answered a Mac on ports 53, 80 and 443, and no workbench on two Macs. libkrun is meant to block the Mac and all of its local network; beyond the router that is [not proven](#not-yet-tried).

#### Limits of a workbench

- **`ssh`, `rsync` and `scp` work only when the hub runs as the user with id 1000.** On another hub an agent can open and remove a workbench, but `open_workbench` says why `ssh` will not work and leaves the commands out, and `ssh` answers `No user exists for uid …`. A hub on a Mac is always such a hub: a Mac's first user has id 501.
- The way in is there only for a turn that starts when the hub has an arm.
- An arm runs **four** sandboxes at once, over all spaces. A fifth workbench is refused until one is removed: by an agent of its space, or by you in Settings → Arms.
- A workbench has 2 CPUs and 4 GB of memory. It asks for 32 GB of disk, but **on a Linux arm the disk is not limited**: a workbench can fill the computer's disk.
- A workbench carries at most **64 connections** at once, and so does a turn, over all its workbenches.
- **A workbench ends, with its files, when the arm restarts,** also for an update.
- A space with its network off opens no workbench, since a workbench has the network. A chat with a message from outside Polvo has none either.
- A turn that runs without a sandbox can open and remove a workbench, but not `ssh` into it. Polvo starts such turns only for its own tests (`POLVO_ACP_COMMAND`).

#### What the hub can do there

The hub can run any program in a sandbox of the arm, at most four sandboxes at once, each with at most 2 CPUs and 4 GB of memory. A sandbox sees no folder of the computer, and nothing in it runs as root. A break in the connection ends the programs that run and keeps the sandboxes. When the arm's program stops, its sandboxes are removed with their files. A Polvo that serves on the same computer keeps its own.

A program can leave nothing on the computer through `/run/sandcrab`, where Sandcrab puts its own files: on a Linux arm that folder is read-only in the sandbox. A Polvo with Sandcrab 0.5.5 or older could leave files in `~/.local/share/polvo-arm/sandcrab/run`. The arm deletes those it may delete when it starts. When your user id is not 1000, the rest belong to another user: stop the arm and delete them as root.

On Linux, `docker ps` shows a second, small container beside each sandbox, with a name that ends in `-relay`. It runs nothing of the sandbox: through it the arm reaches the sandbox, on a port of `127.0.0.1` that asks for a secret of that sandbox.

### Update the hub and its arms together

The hub takes only an arm of its own version. After you update the hub, Settings → Arms shows each arm as **Needs an update** with both versions, and the arm asks again about once a minute. Choose **Update** in its row. No arm updates by itself, and the workbenches that are open on it end.

- The arm hears of it when it asks the hub again. The hub sends no program and no address: the arm downloads the release of the hub's version from Polvo's releases on GitHub, with the installer that is built into it, and only one that is newer than its own.
- It starts the new program once, to see that it runs there, and then puts it in the place of the old one, which stays beside it as `polvo.old`. The service starts the new one. A Polvo that serves on the same computer from the same program gets the new version at its next start.
- A new release can lack the package of one system for some minutes. The row says so, and the arm tries again each time it asks the hub. It installs no other version.
- When something fails, such as the download or a full disk, the old version goes on and the row says why. Choose **Update** again to try again.
- When the hub does not answer the new version for five minutes, or the new version ends three times before that, the arm goes back to the old one and says so in its row. It stays there until you choose **Update** again.

**An arm with Polvo 0.2.7 or older cannot do this, and has no Update button.** Update it one last time by hand, with the command of step 5 of [Join](#join). It also starts the arm again, so the workbenches that are open on it end. The plain [curl command](#install-with-curl) is not enough: it keeps the old service file and the old program goes on running, and the arm has no **Update** button the next time either. An arm that you start by hand, without the service, never has the button: update it by hand, then stop it and start it again.

This does not update Sandcrab or the image of the sandboxes. An arm set up before Sandcrab 0.5.5 must [build the image again](#when-the-row-is-ready-and-a-workbench-does-not-open), and so must the hub for [its own image](#run-on-a-vps), or agents have no `rsync` to send files with.

The arm's log says the same, with the two versions: `This computer runs Polvo A and the hub runs Polvo B. Update the older one. Settings → Arms on the hub says how.` If the arm is the newer of the two, the older one is the hub: update it, and the arm comes online by itself.

**On a Mac, a service that Polvo 0.2.4 or older installed also has no Homebrew in its `PATH`.** An update of the program alone keeps that file, and the arm then says that it does not find `mke2fs`. With `POLVO_INSTALL_ARM_SERVICE=1` the installer writes the file again and starts the service with it.

### Remove an arm

On the hub, choose **Remove** in the arm's row of Settings → Arms. The hub forgets the arm and ends its token: the arm's program says so and stops for good, and a clone of a space on that computer can no longer pull. Nothing on that computer is deleted.

The service stays installed. To remove it, stop it, then delete its file. On Linux, run `systemctl --user disable polvo-arm` before you delete it. [Uninstall](#uninstall) removes it too.

### A space on an arm

An arm can clone a space of its hub with your own `git`: the wiki, the tasks, the agents, the skills and the workflows. The projects and the chats stay on the hub. Copy the command from **Clone this space** in Settings → Arms, and run it on the arm. The command works only for the address that the arm joined. It carries the hub's public HTTPS address (`--public-url`) when the hub has one, as the command that joins does, and else the address of the page. So without a public address, open the page at the address that the arm joined. It looks like this, with your hub's address in all three places:

```sh
git clone -c 'credential.https://polvo.example.com.helper=' -c 'credential.https://polvo.example.com.helper=!PATH="$HOME/.local/bin:$PATH" polvo arm git-credential' 'https://polvo.example.com/git/<space id>'
```

Settings → Arms shows this command for the open space, filled in and with a folder named after the space, once an arm has joined. The id at its end is the one under which the hub serves the space. It is not the `id` in `space.yaml`: with that one, the hub answers `Space not found`. When you type the command yourself, add a name at the end for the folder, or it is called after the id.

After that, `git pull` and `git push` in the folder need nothing typed. When the hub changed something since your last pull, a push is refused: run `git pull --rebase && git push`, as one line, because an agent that writes makes a pull old within seconds.

A push goes to `main` only and only forward, and brings at most 100 commits and 100 MB. It cannot change `space.yaml`, an agent's `agent.yaml` or `SOUL.md`, a `.gitattributes` or a `.gitignore`, and it cannot add an agent, a link or a submodule. It cannot put a file in the place of a folder that Polvo needs, such as `wiki`, but it can delete such a file that is already there. A refused push changes no file on the hub, and `git` shows the reason after `remote:`. The same is true when `git` shows an error of the hub instead (`500`), as with a full disk; the hub's log says why. When the hub is stopped or restarted during a push, says that it could not finish it, or finds a file that an agent changed while it placed the others, some files can be as pushed and the others as before, each of them whole: run `git pull --rebase && git push` for the rest. The folder of the space has to be on one disk: when its `.git` and its `wiki` are on two, no push that changes the wiki is ever finished, and the hub's log names the file. [The contract](../contracts/v1/CHANGES.md#a-space-over-git) has the whole list.

- The two settings are saved in the clone, for the hub's address only. The first is empty: it takes away the helpers that Git has on this computer, such as the Keychain on a Mac, so none of them keeps the token. With the second, Git asks `polvo arm git-credential`, which reads the token from `hub.json` each time. So the token is not in the clone, and after joining again the clone goes on working.
- `polvo arm git-credential` answers only for the address that this computer joined, with the same `https://`, name and port. For another address it says which hub this computer joined, and Git asks you for a user name.
- It needs a computer that joined, and not that `polvo arm` runs. If this computer joined with `--data-dir`, add `--data-dir <folder>` after `git-credential`, with the full path of the same folder: Git runs the command in the clone, where a relative path is not found.

### Not yet tried

This part was built and tried with a hub and `polvo arm` on Linux, started by hand, and the proxy with Caddy 2.11 on the same computer as both.

On 2026-12-26 it was also tried on a Mac, with Polvo 0.2.2 and a hub on a VPS behind Caddy, over the internet. These worked there: the six steps of [Join](#join), the arm shown as **Online**, and the LaunchAgent turned on. The command of **Clone this space** cloned a space, and a push of a change to a wiki note arrived on the hub. The arm came back by itself after the Mac lost the network, was **Online** again after a restart of the Mac, and stopped for good after **Remove** on the hub. An [update](#update-the-hub-and-its-arms-together) from 0.2.2 to 0.2.3, the hub first and then the arm, brought it back **Online**.

On 2026-12-28 workbenches were tried on a Mac, with Polvo 0.2.5 and a hub on a VPS behind Caddy. The hub reached Sandcrab on the arm, and the arm's service found `docker` by its `PATH`. `open_workbench` answered `Cannot connect to the Docker daemon` while Docker Desktop was off, and opened a workbench on libkrun once Docker ran. `remove_workbench` removed it.

On 2026-12-30 a script set up a second, new Mac, with Polvo 0.2.6. It ran the commands of steps 2 and 3 of [Set up a Mac](#set-up-a-mac) with Sandcrab 0.5.7 named, then installed Polvo, joined and turned the service on, and workbenches opened there. With Wi-Fi off and the lid closed for about 7 minutes, the arm came back by itself and a workbench went on with its files.

On 2026-12-31, with Polvo 0.2.7, these worked in workbenches on both Macs: `ssh`, a project sent with `rsync`, a build of Polvo from nothing, four workbenches at once and the fifth refused. One arm was then restarted by hand, with `launchctl kickstart -k`: its workbench ended and `ssh` said so, and the workbench on the other Mac went on.

On 2026-12-31 the [update from the hub](#update-the-hub-and-its-arms-together) was tried on two computers of GitHub, one with Linux and one with macOS, under a real systemd and a real launchd, with hub and arm on the same computer. The releases came from a stand-in for GitHub. The arm waited for a package that was missing, took it when it was there and came back **Online**. It went back to the old version after five minutes without its hub, and after the new one was killed three times, and took the next **Update**. After **Remove** on the hub the service left it stopped. On both systems the installer with `POLVO_INSTALL_ARM_SERVICE=1` started an arm again that ran already; that was tried without open workbenches.

These were not tried:

- **An update of an arm from a real release,** on a Mac that people use, with workbenches open on it.
- **The rest of Git on an arm on a Mac.** The clone and the push above are all that was reported. Not checked there: that `git pull` and `git push` ask for nothing typed, that the Keychain holds no new entry afterwards, and a task moved by a push. Whether the `git` was Apple's or Homebrew's is not known.
- **The LaunchAgent stopped and started by hand,** with the two `launchctl` commands of [The arm's service](#the-arms-service): that the arm goes offline when you stop it and comes back when you start it. The restart above was one command, not a stop and a later start.
- **`polvo-arm.service` at login,** and that the arm goes offline when you stop it.
- **The rest of workbenches on a Mac:** [the steps](#set-up-a-mac) typed by hand, with an installer that takes the latest Sandcrab; step 4 there, on an arm that joined before its setup; a Mac that has libkrun from an older Sandcrab; and that a workbench cannot reach the Mac or the devices of its local network other than the router. The Mac's own address gave no answer, but nothing was shown to listen there. No other device was tried.
- **The steps of [Set up a Linux arm](#set-up-a-linux-arm), as written, on a computer with Docker.** A test on GitHub installs Sandcrab and builds the image the same way, and opens a workbench, uses `ssh`, `rsync` and `scp` in it and removes it on real Docker, with hub and arm in one program. With the two as separate programs, the row and both tools were tried against a stand-in for Docker, which runs no container; `ssh` was not tried there.
- **A hub on your home network, macOS 15 or later.** The hub of the Mac above is not on its home network. macOS may keep the LaunchAgent from the local network until you allow it, even though the join from Terminal worked. Then the arm stays offline on the hub, and the log says `Cannot reach the hub`. Allow it in System Settings → Privacy & Security → Local Network; the arm keeps trying by itself.

## Run on a VPS

Polvo stays on 127.0.0.1. Caddy answers on your domain with HTTPS and passes requests to it. These steps use Ubuntu 24.04 or Debian 13 on x86_64: Sandcrab needs glibc 2.39 or newer.

**Warning.** Agents have the full network and the secrets of the accounts you give them, and the `polvo` user can run Docker, which is as good as root. Treat everything on this server as readable by the agents. Use a server that holds nothing else of value.

1. Point a DNS record of your domain, such as `polvo.example.com`, at the server. Open ports 80 and 443.
2. As root, install Docker and Caddy, and make a user that runs Polvo and keeps running after you log out:

   ```sh
   curl -fsSL https://get.docker.com | sh
   apt-get install -y caddy
   useradd --create-home --shell /bin/bash --groups docker polvo
   loginctl enable-linger polvo
   ```

3. Become that user. `systemctl --user` needs the second line:

   ```sh
   sudo -iu polvo
   export XDG_RUNTIME_DIR=/run/user/$(id -u)
   ```

4. Install Sandcrab and build the `general` template. This can take 20 minutes:

   ```sh
   curl -fsSL https://raw.githubusercontent.com/polvera-org/sandcrab/main/scripts/install.sh | sh
   ~/.sandcrab/dist/current/templates/build.sh base ts-dev general
   ```

5. Install Polvo with a service and your public address:

   ```sh
   curl -fsSL https://github.com/polvera-org/polvo-v2/releases/latest/download/install.sh \
     | POLVO_PUBLIC_URL=https://polvo.example.com POLVO_INSTALL_SERVICE=1 sh
   ```

   The service starts now and after each reboot. It runs `polvo --no-open` with `POLVO_PUBLIC_URL` set; `--public-url` does the same on the command line.
6. As root, replace `/etc/caddy/Caddyfile` with these lines, and run `systemctl reload caddy`:

   ```
   polvo.example.com {
       reverse_proxy 127.0.0.1:4141
   }
   ```

7. Open the link that the installer printed, `https://polvo.example.com/#code=…`, and choose a password. Without it, open `https://polvo.example.com` and enter the code from `cat ~/.local/share/polvo/pairing-code` (as `polvo`). Then follow the first run above.

Create spaces in folders of the `polvo` user, such as `/home/polvo/spaces/team`.

**Update.** As `polvo`, run the command of step 5 again, then `systemctl --user restart polvo`. Running turns stop and can be tried again.

Polvo does not update the image of the sandboxes. The `general` template of Sandcrab 0.5.5 adds `rsync` and `openssh-server`: to give them to agents, run the two commands of step 4 again, which build the template and pin it. The older image goes on working without them.

Version 0.1.0 wrote some of its files as root. After an update from it, run `chown -R polvo: /home/polvo/.local/share/polvo` as root once, or Claude Code can look signed out.

**Back up** `~/.local/share/polvo` and the folders of your spaces and projects. The data directory holds the database, the encrypted secrets and their key. Stop Polvo first, with `systemctl --user stop polvo`, so the copy of the database is whole.

**Slow copies to an arm far away (optional).** When packets get lost on the way to an arm, a large `rsync` or `scp` into a workbench there can crawl. The kernel's `bbr` congestion control can help. On one hub, 100 MB to a workbench did not arrive in 9 minutes without it and took under 30 seconds with it. First note what `sysctl net.ipv4.tcp_congestion_control` says, usually `cubic`. Then try `bbr` until the next reboot:

```sh
sudo modprobe tcp_bbr
sudo sysctl -w net.ipv4.tcp_congestion_control=bbr
```

To keep it after a reboot, write two files. The first loads the module at boot, before the second is applied:

```sh
echo tcp_bbr | sudo tee /etc/modules-load.d/bbr.conf
echo net.ipv4.tcp_congestion_control=bbr | sudo tee /etc/sysctl.d/99-bbr.conf
```

To undo it, delete the two files and set the value you noted, as in `sudo sysctl -w net.ipv4.tcp_congestion_control=cubic`. It is a setting of the whole server: every connection made from then on uses it, not only Polvo's. It changes only what the server sends, so a copy from a workbench back to the hub is as before. The two files were not tried.

**Logs:** `journalctl --user -u polvo`. **Forgotten password:** `polvo reset-password`, then `systemctl --user restart polvo` and read the new code as in step 7. **Sign-in keeps waiting:** `polvo reset-sign-in-wait`, then sign in at once.

## Uninstall

From an extracted release tarball:

```sh
./uninstall.sh
```

Uninstall removes the `polvo` binary and any login autostart service, an arm's too. It keeps an arm's `hub.json`, so remove the arm on its hub. It does not delete spaces, attached projects, or the data directory. Remove those yourself if you want a full wipe.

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

See [local development](dev/local.md) for the contributor workflow and [release packaging](release.md) for CI artifacts. [How Polvo works](how-it-works.md) says what agents get in their sandbox and what Polvo saves.
