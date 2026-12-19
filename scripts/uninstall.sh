#!/usr/bin/env bash
set -euo pipefail

PREFIX="${PREFIX:-$HOME/.local}"
BIN="$PREFIX/bin/polvo"

if [[ -f "$BIN" ]]; then
  rm -f "$BIN"
  echo "Removed $BIN"
else
  echo "No Polvo binary at $BIN"
fi

echo "Spaces, attached projects, and the Polvo data directory were left in place."
echo "macOS data: ~/Library/Application Support/org.polvera.Polvo"
echo "Linux data: \${XDG_DATA_HOME:-~/.local/share}/polvo"
