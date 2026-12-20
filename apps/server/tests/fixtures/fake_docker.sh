#!/bin/sh
# Stands in for docker in the sign-in tests: a slow install, then a login that prints its page.
# The install fails when the data folder has a file named fail-install.
case "$*" in
  *"bash -lc"*)
    root=$(printf '%s\n' "$@" | sed -n 's|:/opt/polvo$||p' | head -n 1)
    sleep 3
    if [ -e "$root/../../fail-install" ]; then
      echo "curl: could not resolve host" >&2
      exit 1
    fi
    dist="$root/claude-agent-acp/node_modules/@agentclientprotocol/claude-agent-acp/dist"
    mkdir -p "$root/bin" "$dist"
    touch "$root/READY" "$root/bin/claude" "$root/bin/agy" "$dist/index.js"
    ;;
  *"auth login"*)
    sleep 1
    echo "Visit https://claude.example/login to sign in"
    sleep 20
    ;;
  *"auth status"*)
    echo '{"loggedIn":false}'
    ;;
esac
