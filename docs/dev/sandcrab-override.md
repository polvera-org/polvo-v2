# Sandcrab Dependency Resolution & Optional Sibling Override

Polvo pins `sandcrab-agent`, `sandcrab-sdk`, `sandcrab-server`, `sandcrab-workflow` and, for the tests, `sandcrab-core` to a release tag of [Sandcrab](https://github.com/polvera-org/sandcrab) in the root `Cargo.toml` and commits `Cargo.lock`.

- Feature policy for `sandcrab-agent`, `sandcrab-sdk` and `sandcrab-server`: `default-features = false, features = ["docker", "libkrun"]`.
- `host-sandbox` is **never** enabled in Polvo, so `sandcrab-guest` is not pulled into the dependency graph.

## Using a local sibling checkout (temporary override)

Do **not** commit local path overrides into `.cargo/config.toml`. Instead, pass Cargo `--config` flags on the command line:

```sh
cargo test -p polvo \
  --config 'patch."https://github.com/polvera-org/sandcrab".sandcrab-agent.path="../sandcrab/crates/sandcrab-agent"' \
  --config 'patch."https://github.com/polvera-org/sandcrab".sandcrab-sdk.path="../sandcrab/crates/sandcrab-sdk"' \
  --config 'patch."https://github.com/polvera-org/sandcrab".sandcrab-server.path="../sandcrab/crates/sandcrab-server"' \
  --config 'patch."https://github.com/polvera-org/sandcrab".sandcrab-core.path="../sandcrab/crates/sandcrab-core"' \
  --config 'patch."https://github.com/polvera-org/sandcrab".sandcrab-workflow.path="../sandcrab/crates/sandcrab-workflow"'
```

Or put the equivalent `[patch."https://github.com/polvera-org/sandcrab"]` table in your **user-level** `~/.cargo/config.toml` while testing an upstream change.

## Verification

`scripts/check.sh` runs both:

```sh
cargo tree -p polvo -e features | grep host-sandbox   # must print nothing
cargo tree -p polvo -i sandcrab-guest                # must match nothing
```
