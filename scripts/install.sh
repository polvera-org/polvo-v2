#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PREFIX="${PREFIX:-$HOME/.local}"
BIN_DIR="$PREFIX/bin"
SRC="${POLVO_BIN:-$ROOT_DIR/polvo}"

if [[ ! -x "$SRC" && -x "$ROOT_DIR/../target/release/polvo" ]]; then
  SRC="$ROOT_DIR/../target/release/polvo"
fi
if [[ ! -f "$SRC" ]]; then
  echo "Polvo binary not found. Run this script from a release tarball or set POLVO_BIN." >&2
  exit 1
fi

mkdir -p "$BIN_DIR"
install -m 755 "$SRC" "$BIN_DIR/polvo"

echo "Installed $BIN_DIR/polvo"
echo "Start with: polvo serve --runtime live --port 4141"
echo "Spaces and the Polvo data directory are left untouched."
if [[ ":$PATH:" != *":$BIN_DIR:"* ]]; then
  echo "Add $BIN_DIR to PATH if the polvo command is not found."
fi
