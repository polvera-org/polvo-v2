#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PREFIX="${PREFIX:-$HOME/.local}"
BIN="$PREFIX/bin/polvo"

if [[ -f "$ROOT_DIR/service.sh" ]]; then
  # shellcheck source=service.sh
  source "$ROOT_DIR/service.sh"
elif [[ -f "$ROOT_DIR/scripts/service.sh" ]]; then
  # shellcheck source=scripts/service.sh
  source "$ROOT_DIR/scripts/service.sh"
elif [[ -f "$ROOT_DIR/../scripts/service.sh" ]]; then
  # shellcheck source=../scripts/service.sh
  source "$ROOT_DIR/../scripts/service.sh"
fi

if declare -F uninstall_autostart_service >/dev/null 2>&1; then
  uninstall_autostart_service
fi

if [[ -f "$BIN" ]]; then
  rm -f "$BIN"
  echo "Removed $BIN"
else
  echo "No Polvo binary at $BIN"
fi

# The version that an arm kept when it updated itself.
rm -f "$BIN.old"

echo "Spaces, attached projects, and the Polvo data directory were left in place."
echo "macOS data: ~/Library/Application Support/org.polvera.Polvo"
echo "Linux data: \${XDG_DATA_HOME:-~/.local/share}/polvo"
echo "An arm keeps its hub's address and its token in org.polvera.Polvo-Arm (macOS) or polvo-arm (Linux), beside those."
echo "Remove the arm on its hub too."
