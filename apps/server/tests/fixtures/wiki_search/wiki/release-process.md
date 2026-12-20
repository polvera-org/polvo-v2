# Release process

Releases leave from `main` every Tuesday. Bump the version in `Cargo.toml`, write the changelog,
and push a signed tag `vX.Y.Z`. CI builds the binaries and publishes them.

## Freeze

No feature merges after Monday noon. Fixes only.
