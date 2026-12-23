# Release packaging

Polvo releases are GitHub Actions artifacts: one tarball per supported host, each containing the `polvo` binary with the React app embedded. The curl installer downloads the unversioned tarball for the current machine.

## Local package

```sh
./scripts/package.sh
```

That builds the web app, builds `target/release/polvo`, and writes:

- `dist/release/polvo-<version>-<os>-<arch>.tar.gz`
- `dist/release/polvo-<os>-<arch>.tar.gz`
- `dist/release/install.sh`

Install from the extracted tarball with `./install.sh`. The curl installer is `./install.sh` at the repository root. Neither path deletes spaces or the data directory.

Rehearse the packaged binary on this machine:

```sh
./scripts/rehearse-install.sh
```

The rehearsal installs into a temporary prefix, starts the release binary outside the source tree, creates a space, restarts, reconnects, then uninstalls and checks that the space and attached project are still present.

Rehearse a Linux binary behind Caddy, as on a VPS. It needs Docker and a binary for the Docker host's architecture:

```sh
./scripts/rehearse-vps.sh path/to/linux/polvo
```

It sets the password with the pairing code, then checks the `Secure` cookie, the wait after wrong passwords, foreign origins, sign-out, a restart and `polvo reset-password`, all through the proxy.

## CI

- [`.github/workflows/ci.yml`](../.github/workflows/ci.yml) runs the fixture gate on Linux x86_64 for pushes to main and pull requests.
- [`.github/workflows/release.yml`](../.github/workflows/release.yml) builds Linux x86_64 and macOS aarch64 tarballs. On macOS it first runs the fixture gate, and a failure there means no macOS tarball. To know before you tag, start it by hand on main: `gh workflow run release.yml --ref main`. On a `v*` tag each system adds its tarball and `install.sh` to the GitHub Release when its build is done: the first one creates the release with its files, the other adds its own. A late macOS runner does not hold back the Linux package. Until the other system's tarball is there, the installer on that system installs the newest release that has one. A version asked for with `POLVO_VERSION` is never replaced by another. If a release job fails, rerun all jobs, not only the failed one: a job that uploaded into the other's unpublished release can lose its files with it. If a runner was killed while it uploaded, delete the draft release it left before the rerun. `workflow_dispatch` builds the same artifacts without publishing.
- [`.github/workflows/deploy.yml`](../.github/workflows/deploy.yml) puts a `v*` tag of main live on the maintainer's VPS. Its SSH key can run only [`scripts/deploy-vps.sh`](../scripts/deploy-vps.sh). That script builds the tag, restarts Polvo, and puts the previous binary back if the site does not answer. The restart stops the turns that are running.

The fixture gate is `./scripts/check.sh`. Live Docker tests stay opt-in and are not part of the default CI job.

## Versioning

The tarball version comes from `[workspace.package] version` in `Cargo.toml`. Tag releases as `v` plus that version, for example `v0.1.0`. The curl installer uses the unversioned `polvo-macos-aarch64.tar.gz` and `polvo-linux-x86_64.tar.gz` assets from the latest release.
