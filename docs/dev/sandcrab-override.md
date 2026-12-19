# Sandcrab Dependency Resolution & Optional Sibling Override

Polvo pins `sandcrab-agent` and `sandcrab-sdk` to a specific Git commit in the root `Cargo.toml` and commits `Cargo.lock`.

- Feature policy: `default-features = false, features = ["docker", "libkrun"]`.
- `host-sandbox` is **never** enabled in Polvo, so `sandcrab-guest` is not pulled into the dependency graph.

## Using a local sibling checkout (temporary override)

Do **not** commit local path overrides into `.cargo/config.toml`. Instead, pass Cargo `--config` flags on the command line:

```sh
cargo test -p polvo \
  --config 'patch."https://github.com/polvera-org/sandcrab".sandcrab-agent.path="../sandcrab/crates/sandcrab-agent"' \
  --config 'patch."https://github.com/polvera-org/sandcrab".sandcrab-sdk.path="../sandcrab/crates/sandcrab-sdk"'
```

Or put the equivalent `[patch."https://github.com/polvera-org/sandcrab"]` table in your **user-level** `~/.cargo/config.toml` while testing an upstream change.

## Verification

```sh
cargo tree -p polvo -e features | grep host-sandbox   # must print nothing
cargo tree -p polvo -i sandcrab-guest                # must match nothing
```
