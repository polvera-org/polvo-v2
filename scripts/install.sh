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

# The service writes the pairing code into its data folder until a password is set, a new code on
# each start. The link carries it after `#`, so the first screen asks only for a password.
if [[ "$(uname -s)" == "Darwin" ]]; then
  code_file="$HOME/Library/Application Support/org.polvera.Polvo/pairing-code"
else
  code_file="${XDG_DATA_HOME:-$HOME/.local/share}/polvo/pairing-code"
fi

print_first_run_link() {
  local address="${1%/}" code="" tries=0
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

# An arm that updates itself runs this of the new version, with PREFIX and POLVO_NONINTERACTIVE=1: it
# must then only put the program into the folder.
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

# Whoever asks for the arm's service is not asked about Polvo's: a yes would start a Polvo on the arm.
if [[ "${POLVO_INSTALL_SERVICE:-}" == "1" ]] ||
  { [[ "${POLVO_INSTALL_ARM_SERVICE:-}" != "1" ]] && ask_yes_no "$service_prompt" "n"; }; then
  # A code left by an earlier start is stale once the service starts again.
  rm -f "$code_file"
  install_autostart_service "$BIN_DIR/polvo"
  print_first_run_link "${POLVO_PUBLIC_URL:-http://127.0.0.1:4141}"
elif [[ "${POLVO_INSTALL_ARM_SERVICE:-}" != "1" ]]; then
  echo "Start Polvo by typing: polvo"
fi

# The arm's service only reads what a join wrote, so it is offered once this computer has joined.
arm_hub_file="$(polvo_arm_hub_file)"
arm_prompt="This computer is an arm of a hub. Install a service so the arm starts at login? [y/N] "
if [[ "${POLVO_INSTALL_ARM_SERVICE:-}" == "1" ]] ||
  { [[ -s "$arm_hub_file" ]] && ask_yes_no "$arm_prompt" "n"; }; then
  install_arm_service "$BIN_DIR/polvo"
  if [[ ! -s "$arm_hub_file" ]]; then
    echo "This computer has not joined a hub, so the service stops at once. Make a code on the hub, run:"
    echo "  $BIN_DIR/polvo arm --hub <address> --code <code>"
    echo "stop it with Ctrl+C once it says Connected, and run this installer again."
  fi
fi
