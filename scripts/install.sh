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

# The service writes the pairing code into its data folder until a password is set. The link
# carries it after `#`, so the browser keeps it and the first screen asks only for a password.
print_first_run_link() {
  local address="${1%/}" code_file code="" tries=0
  if [[ "$(uname -s)" == "Darwin" ]]; then
    code_file="$HOME/Library/Application Support/org.polvera.Polvo/pairing-code"
  else
    code_file="${XDG_DATA_HOME:-$HOME/.local/share}/polvo/pairing-code"
  fi
  while [[ $tries -lt 20 ]]; do
    if [[ -s "$code_file" ]]; then
      code="$(tr -d '[:space:]' <"$code_file")"
      break
    fi
    sleep 0.5
    tries=$((tries + 1))
  done
  if [[ -n "$code" ]]; then
    echo "Open this link to set your password: $address/#code=$code"
  else
    echo "Open $address and sign in."
  fi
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
  print_first_run_link "${POLVO_PUBLIC_URL:-http://127.0.0.1:4141}"
else
  echo "Start Polvo by typing: polvo"
fi
