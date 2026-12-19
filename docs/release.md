# Release packaging

Polvo releases are GitHub Actions artifacts: one tarball per supported host, each containing the `polvo` binary with the React app embedded.

## Local package

```sh
./scripts/package.sh
```

That builds the web app, builds `target/release/polvo`, and writes `dist/release/polvo-<version>-<os>-<arch>.tar.gz`.

Install and uninstall from the extracted tarball with `./install.sh` and `./uninstall.sh`. Neither script deletes spaces or the data directory.

Rehearse the packaged binary on this machine:

```sh
./scripts/rehearse-install.sh
```

The rehearsal installs into a temporary prefix, starts the release binary outside the source tree, creates a space, restarts, reconnects, then uninstalls and checks that the space and attached project are still present.

## CI

- [`.github/workflows/ci.yml`](../.github/workflows/ci.yml) runs the fixture gate on Linux x86_64 and macOS Apple Silicon for pushes and pull requests.
- [`.github/workflows/release.yml`](../.github/workflows/release.yml) builds Linux x86_64, Linux aarch64, and macOS aarch64 tarballs. A `v*` tag publishes those tarballs to a GitHub Release. `workflow_dispatch` builds the same artifacts without publishing.

The fixture gate is `./scripts/check.sh`. Live Docker tests stay opt-in and are not part of the default CI job.

## Versioning

The tarball version comes from `[workspace.package] version` in `Cargo.toml`. Tag releases as `v` plus that version, for example `v0.1.0`.
