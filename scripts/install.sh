#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PREFIX="${PREFIX:-$HOME/.local}"
BIN_DIR="$PREFIX/bin"
SRC="${POLVO_BIN:-$ROOT_DIR/polvo}"

if [[ -f "$ROOT_DIR/service.sh" ]]; then
  # shellcheck source=service.sh
  source "$ROOT_DIR/service.sh"
elif [[ -f "$ROOT_DIR/scripts/service.sh" ]]; then
  # shellcheck source=scripts/service.sh
  source "$ROOT_DIR/scripts/service.sh"
else
  echo "service.sh not found next to the installer." >&2
  exit 1
fi

if [[ ! -x "$SRC" && -x "$ROOT_DIR/../target/release/polvo" ]]; then
  SRC="$ROOT_DIR/../target/release/polvo"
fi
if [[ ! -f "$SRC" ]]; then
  echo "Polvo binary not found. Run this script from a release tarball or set POLVO_BIN." >&2
  exit 1
fi

ask_yes_no() {
  local prompt="$1"
  local default="$2"
  local reply=""

  if [[ "${POLVO_NONINTERACTIVE:-0}" == "1" ]]; then
    [[ "$default" == "y" ]]
    return
  fi

  if [[ -r /dev/tty ]]; then
    printf '%s' "$prompt" >/dev/tty
    IFS= read -r reply </dev/tty || true
  else
    [[ "$default" == "y" ]]
    return
  fi

  reply="$(printf '%s' "$reply" | tr '[:upper:]' '[:lower:]')"
  if [[ -z "$reply" ]]; then
    reply="$default"
  fi
  [[ "$reply" == "y" || "$reply" == "yes" ]]
}

mkdir -p "$BIN_DIR"
install -m 755 "$SRC" "$BIN_DIR/polvo"

echo "Installed $BIN_DIR/polvo"
echo "Spaces and the Polvo data directory are left untouched."
if [[ ":$PATH:" != *":$BIN_DIR:"* ]]; then
  echo "Add $BIN_DIR to PATH if the polvo command is not found."
fi

service_prompt="Install a login autostart service so Polvo starts automatically? [y/N] "
if [[ "$(uname -s)" == "Linux" ]]; then
  service_prompt="Install a systemd user service so Polvo starts automatically? [y/N] "
elif [[ "$(uname -s)" == "Darwin" ]]; then
  service_prompt="Install a macOS LaunchAgent so Polvo starts automatically at login? [y/N] "
fi

if [[ "${POLVO_INSTALL_SERVICE:-}" == "1" ]] || ask_yes_no "$service_prompt" "n"; then
  install_autostart_service "$BIN_DIR/polvo"
  echo "Open ${POLVO_PUBLIC_URL:-http://127.0.0.1:4141}. On the first run, enter the pairing code from the service logs and choose a password."
else
  echo "Start Polvo by typing: polvo"
fi
