#!/usr/bin/env bash
# Run a Linux polvo behind Caddy in Docker, as on a VPS, and sign in through
# the proxy with curl. Needs Docker and a Linux polvo binary for the Docker
# host's architecture, such as the release tarball's, or one built with:
#
#   docker run --rm -v "$PWD":/src:ro -v polvo-target:/target \
#     -e CARGO_TARGET_DIR=/target -w /src rust:1-bookworm cargo build -p polvo
#
# and copied out of the polvo-target volume. Remove the volume afterwards.
# The made-up domain polvo.test gets a certificate from Caddy's own authority.
set -euo pipefail

BIN="${1:?usage: scripts/rehearse-vps.sh <linux polvo binary>}"
BIN="$(cd "$(dirname "$BIN")" && pwd)/$(basename "$BIN")"
PORT="${POLVO_REHEARSE_VPS_PORT:-8443}"
URL="https://polvo.test:${PORT}"
APP=polvo-rehearse-vps
PROXY=polvo-rehearse-vps-caddy
WORKDIR="$(mktemp -d "${TMPDIR:-/tmp}/polvo-rehearse-vps-XXXXXX")"
JAR="$WORKDIR/cookies"
OTHER_JAR="$WORKDIR/other-cookies"
PASSWORD="rehearsal password"
SIGN_IN='{"password":"rehearsal password"}'

cleanup() {
  docker rm -f "$PROXY" "$APP" >/dev/null 2>&1 || true
  rm -rf "$WORKDIR"
}
trap cleanup EXIT

cat >"$WORKDIR/Caddyfile" <<EOF
polvo.test:${PORT} {
  tls internal
  reverse_proxy 127.0.0.1:4141
}
EOF

# Polvo listens on 127.0.0.1 only. Caddy shares the container's network, as
# it shares the host's on a VPS. The loop restarts polvo when it is killed.
docker run -d --name "$APP" -p "127.0.0.1:${PORT}:${PORT}" \
  -v "$BIN":/usr/local/bin/polvo:ro debian:bookworm-slim sh -c "
    while true; do
      polvo --runtime scripted --data-dir /data --no-open \
        --public-url ${URL} >>/server.log 2>&1
      sleep 0.5
    done" >/dev/null
docker run -d --name "$PROXY" --network "container:$APP" \
  -v "$WORKDIR/Caddyfile":/etc/caddy/Caddyfile:ro caddy:2 >/dev/null

request() {
  curl -sS -k --resolve "polvo.test:${PORT}:127.0.0.1" \
    -H "Origin: ${URL}" -o /dev/null -w '%{http_code}' "$@"
}

json() {
  request -H "Content-Type: application/json" "$@"
}

expect() {
  local want="$1" got="$2" what="$3"
  if [[ "$got" != "$want" ]]; then
    echo "FAIL: $what: got $got, want $want" >&2
    docker exec "$APP" cat /server.log >&2 || true
    exit 1
  fi
  echo "ok: $what"
}

restart_polvo() {
  docker exec "$APP" sh -c ': >/server.log; kill $(pidof polvo)'
  for _ in $(seq 1 100); do
    if docker exec "$APP" grep -q "Data directory" /server.log 2>/dev/null; then
      return 0
    fi
    sleep 0.1
  done
  echo "FAIL: polvo did not start again" >&2
  exit 1
}

pairing_code() {
  local code=""
  for _ in $(seq 1 20); do
    code="$(docker exec "$APP" sh -c "awk -F': ' '/^Pairing code/ { print \$2; exit }' /server.log")"
    [[ -n "$code" ]] && break
    sleep 0.1
  done
  echo "$code"
}

echo "==> Wait for Polvo and Caddy"
for _ in $(seq 1 100); do
  [[ "$(request "$URL/api/v1/auth" 2>/dev/null || true)" == 200 ]] && break
  sleep 0.2
done
expect 200 "$(request "$URL/api/v1/auth")" "status through the proxy"
CODE="$(pairing_code)"
test -n "$CODE"
SETUP="$(printf '{"code":"%s","password":"%s"}' "$CODE" "$PASSWORD")"
WRONG_SETUP="$(printf '{"code":"wrong","password":"%s"}' "$PASSWORD")"
SECOND_SETUP="$(printf '{"code":"%s","password":"other password"}' "$CODE")"

echo "==> First run"
expect 401 "$(request "$URL/api/v1/spaces")" "spaces need sign-in"
expect 401 "$(json -d "$WRONG_SETUP" "$URL/api/v1/auth/setup")" \
  "wrong pairing code"
sleep 0.3 # every wrong try makes the next one wait
expect 204 "$(json -c "$JAR" -d "$SETUP" "$URL/api/v1/auth/setup")" \
  "pairing code and new password"
grep -q "polvo_session" "$JAR"
curl -sS -k --resolve "polvo.test:${PORT}:127.0.0.1" -H "Origin: ${URL}" -D - -o /dev/null \
  -H "Content-Type: application/json" -d "$SIGN_IN" "$URL/api/v1/auth/sign-in" \
  | grep -i '^set-cookie:' | grep -q 'Secure'
echo "ok: the cookie is Secure"
expect 200 "$(request -b "$JAR" "$URL/api/v1/spaces")" "signed in through the proxy"
expect 409 "$(json -d "$SECOND_SETUP" "$URL/api/v1/auth/setup")" \
  "the code stops working"

echo "==> Wrong passwords wait"
expect 401 "$(json -d '{"password":"wrong one"}' "$URL/api/v1/auth/sign-in")" "first wrong password"
expect 429 "$(json -d '{"password":"wrong two"}' "$URL/api/v1/auth/sign-in")" "second try too soon"
sleep 0.3
expect 401 "$(json -d '{"password":"wrong three"}' "$URL/api/v1/auth/sign-in")" "after the wait"
sleep 0.6
expect 204 "$(json -c "$OTHER_JAR" -d "$SIGN_IN" "$URL/api/v1/auth/sign-in")" \
  "right password after the wait"

echo "==> Other origins"
expect 403 "$(curl -sS -k --resolve "polvo.test:${PORT}:127.0.0.1" -o /dev/null -w '%{http_code}' \
  -H "Origin: https://evil.test" -H "Content-Type: application/json" \
  -d "$SIGN_IN" "$URL/api/v1/auth/sign-in")" "a foreign origin"

echo "==> Restart keeps sessions"
restart_polvo
sleep 0.5
if docker exec "$APP" grep -q "Pairing code" /server.log; then
  echo "FAIL: a pairing code after the password was set" >&2
  exit 1
fi
expect 200 "$(request -b "$JAR" "$URL/api/v1/spaces")" "first browser after restart"
expect 200 "$(request -b "$OTHER_JAR" "$URL/api/v1/spaces")" "second browser after restart"

echo "==> Sign out"
expect 204 "$(request -b "$JAR" -c "$JAR" -X POST "$URL/api/v1/auth/sign-out")" "sign out"
expect 401 "$(request -b "$JAR" "$URL/api/v1/spaces")" "signed out"
expect 200 "$(request -b "$OTHER_JAR" "$URL/api/v1/spaces")" "the other browser stays signed in"

echo "==> Reset the password"
docker exec "$APP" polvo reset-password --data-dir /data
restart_polvo
expect 401 "$(request -b "$OTHER_JAR" "$URL/api/v1/spaces")" "reset signs every browser out"
test -n "$(pairing_code)"
echo "ok: a new pairing code"

echo "PASS: first run, sign-in, wait, sign-out, restart and reset behind Caddy"
