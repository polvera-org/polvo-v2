#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

PORT="${POLVO_REHEARSE_PORT:-4211}"
WORKDIR="$(mktemp -d "${TMPDIR:-/tmp}/polvo-rehearse-XXXXXX")"
PREFIX="$WORKDIR/prefix"
DATA_DIR="$WORKDIR/data"
SPACE_DIR="$WORKDIR/space"
PROJECT_DIR="$WORKDIR/project"
COOKIE_JAR="$WORKDIR/cookies"
LOG="$WORKDIR/server.log"
PID=""

cleanup() {
  if [[ -n "$PID" ]] && kill -0 "$PID" 2>/dev/null; then
    kill "$PID" 2>/dev/null || true
    wait "$PID" 2>/dev/null || true
  fi
  rm -rf "$WORKDIR"
}
trap cleanup EXIT

PASSWORD="rehearsal password"

wait_for_start() {
  local deadline=$((SECONDS + 20))
  while (( SECONDS < deadline )); do
    if grep -q "Data directory" "$LOG" 2>/dev/null; then
      return 0
    fi
    sleep 0.1
  done
  echo "Timed out waiting for the server" >&2
  cat "$LOG" >&2 || true
  return 1
}

start_server() {
  : > "$LOG"
  "$PREFIX/bin/polvo" --runtime scripted --port "$PORT" --data-dir "$DATA_DIR" --no-open >"$LOG" 2>&1 &
  PID=$!
  wait_for_start
}

stop_server() {
  if [[ -n "$PID" ]] && kill -0 "$PID" 2>/dev/null; then
    kill "$PID" 2>/dev/null || true
    wait "$PID" 2>/dev/null || true
  fi
  PID=""
}

# The first sign-in: the pairing code from the log and a new password.
set_up_password() {
  local code
  code="$(awk -F': ' '/^Pairing code/ { print $2; exit }' "$LOG")"
  test -n "$code"
  curl -fsS -c "$COOKIE_JAR" -b "$COOKIE_JAR" \
    -H "Origin: http://127.0.0.1:${PORT}" \
    -H "Content-Type: application/json" \
    -d "{\"code\":\"${code}\",\"password\":\"${PASSWORD}\"}" \
    "http://127.0.0.1:${PORT}/api/v1/auth/setup" >/dev/null
}

sign_in() {
  curl -fsS -c "$COOKIE_JAR" -b "$COOKIE_JAR" \
    -H "Origin: http://127.0.0.1:${PORT}" \
    -H "Content-Type: application/json" \
    -d "{\"password\":\"${PASSWORD}\"}" \
    "http://127.0.0.1:${PORT}/api/v1/auth/sign-in" >/dev/null
}

echo "==> Packaging host release"
SKIP_BUILD="${SKIP_BUILD:-0}" ./scripts/package.sh

ARCHIVE="$(ls -1 dist/release/polvo-*-"$(uname -s | tr '[:upper:]' '[:lower:]' | sed 's/darwin/macos/')"-*.tar.gz | tail -n 1)"
mkdir -p "$WORKDIR/extract"
tar -xzf "$ARCHIVE" -C "$WORKDIR/extract"
PKG_DIR="$(find "$WORKDIR/extract" -mindepth 1 -maxdepth 1 -type d | head -n 1)"

echo "==> Installing into $PREFIX"
POLVO_NONINTERACTIVE=1 PREFIX="$PREFIX" "$PKG_DIR/install.sh"
test -x "$PREFIX/bin/polvo"

mkdir -p "$SPACE_DIR" "$PROJECT_DIR"
echo "keep-me" > "$PROJECT_DIR/README.md"

echo "==> First start from a directory that is not the source tree"
cd "$WORKDIR"
start_server
HTML="$(curl -fsS "http://127.0.0.1:${PORT}/")"
echo "$HTML" | grep -qi 'id="root"'
set_up_password
curl -fsS -b "$COOKIE_JAR" "http://127.0.0.1:${PORT}/api/v1/health" | grep -q '"runtime_mode":"scripted"'
curl -fsS -b "$COOKIE_JAR" \
  -H "Origin: http://127.0.0.1:${PORT}" \
  -H "Content-Type: application/json" \
  -d "{\"root_path\":\"${SPACE_DIR}\",\"name\":\"Rehearsal\"}" \
  "http://127.0.0.1:${PORT}/api/v1/spaces" | grep -q '"id"'
SPACE_ID="$(curl -fsS -b "$COOKIE_JAR" "http://127.0.0.1:${PORT}/api/v1/spaces" | python3 -c 'import json,sys; print(json.load(sys.stdin)["spaces"][0]["id"])')"
curl -fsS -b "$COOKIE_JAR" \
  -H "Origin: http://127.0.0.1:${PORT}" \
  -H "Content-Type: application/json" \
  -d "{\"local_path\":\"${PROJECT_DIR}\"}" \
  "http://127.0.0.1:${PORT}/api/v1/spaces/${SPACE_ID}/projects" >/dev/null

echo "==> Restart: the browser stays signed in, and prints no pairing code"
stop_server
start_server
if grep -q "Pairing code" "$LOG"; then
  echo "FAIL: a pairing code after the password was set" >&2
  exit 1
fi
curl -fsS -b "$COOKIE_JAR" "http://127.0.0.1:${PORT}/api/v1/spaces" | grep -q "$SPACE_ID"
rm -f "$COOKIE_JAR"
sign_in
curl -fsS -b "$COOKIE_JAR" "http://127.0.0.1:${PORT}/api/v1/spaces" | grep -q "$SPACE_ID"
stop_server

echo "==> Uninstall without deleting spaces or projects"
PREFIX="$PREFIX" "$ROOT_DIR/scripts/uninstall.sh"
test ! -e "$PREFIX/bin/polvo"
test -d "$SPACE_DIR"
test -f "$SPACE_DIR/space.yaml" || test -d "$SPACE_DIR/.git"
test -f "$PROJECT_DIR/README.md"
test -d "$DATA_DIR"

echo "PASS: install, first start, restart, sign-in, and uninstall rehearsal"
