#!/bin/sh
# Stands in for the sandbox in the sign-in tests: a slow install, then a login (Claude Code or
# Antigravity) that prints its page. It gets <guest folder>=<host folder>…, then -- and what to run.
# The install fails when the data folder has a file named fail-install, and takes an hour when
# it has one named slow-install.
#
# <data folder>/running/<install or login>-<pid> stays after the end; the pid says if it runs.
for arg in "$@"; do
  case "$arg" in /opt/polvo=*) root="${arg#*=}" ;; esac
done
data="$root/../.."
mkdir -p "$data/running"

case "$*" in
  *"bash -lc"*)
    touch "$data/running/install-$$"
    if [ -e "$data/slow-install" ]; then
      exec sleep 3600
    fi
    sleep 1
    if [ -e "$data/fail-install" ]; then
      echo "curl: could not resolve host" >&2
      exit 1
    fi
    dist="$root/claude-agent-acp/node_modules/@agentclientprotocol/claude-agent-acp/dist"
    mkdir -p "$root/bin" "$dist"
    echo "$*" | grep -E '^(claude|acp|agy)=' > "$root/READY"
    touch "$root/bin/claude" "$root/bin/agy" "$dist/index.js"
    ;;
  *"auth login"* | *"acp --login"*)
    touch "$data/running/login-$$"
    sleep 1
    echo "Visit https://claude.example/login to sign in"
    exec sleep 20
    ;;
esac
