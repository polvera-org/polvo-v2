#!/usr/bin/env bash
# Builds a release tag and puts it live on the maintainer's VPS.
#
# .github/workflows/deploy.yml runs it over SSH. The deploy key can run only this script, which
# reads the tag from the SSH command. By hand, on the VPS: scripts/deploy-vps.sh v0.1.0
#
# It runs in a clone that only deploys use, never in a project folder that agents can write.
set -euo pipefail

BIN="$HOME/polvo/bin/polvo"

fail() {
  echo "deploy: $*" >&2
  exit 1
}

answers() {
  for _ in $(seq 30); do
    if curl -fsS -o /dev/null --max-time 5 "$POLVO_PUBLIC_URL"; then
      return 0
    fi
    sleep 1
  done
  return 1
}

# A function, so that bash has read all of it before the checkout replaces this file.
main() {
  local tag="${1:-${SSH_ORIGINAL_COMMAND:-}}"
  [[ "$tag" =~ ^v[0-9][0-9A-Za-z.-]*$ ]] || fail "expected a tag such as v0.1.0"

  cd "$(dirname "${BASH_SOURCE[0]}")/.."
  # shellcheck source=/dev/null
  source "$HOME/polvo/polvo.env"
  # shellcheck source=/dev/null
  source "$HOME/polvo/env.sh"
  exec 9>"$HOME/polvo/deploy.lock"
  flock 9

  git fetch --quiet --tags origin main
  git merge-base --is-ancestor "refs/tags/$tag" origin/main || fail "$tag is not on main"
  git checkout --quiet --detach "refs/tags/$tag"
  npm ci --silent
  npm run build
  nice cargo build --release --locked -p polvo

  cp "$BIN" "$BIN.previous"
  install -m 755 target/release/polvo "$BIN"
  if systemctl --user restart polvo && answers; then
    echo "deploy: $tag is live at $POLVO_PUBLIC_URL"
    return
  fi
  journalctl --user -u polvo -n 30 --no-pager >&2
  install -m 755 "$BIN.previous" "$BIN"
  systemctl --user restart polvo
  answers || fail "$tag does not answer, and neither does the previous version"
  fail "$tag does not answer; the previous version is back"
}

main "$@"
exit
