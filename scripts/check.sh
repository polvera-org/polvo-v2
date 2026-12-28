#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

USAGE="Usage: scripts/check.sh [--skip-install] [fast | rust | e2e [playwright options]]
Without a part, it runs all three."

SKIP_INSTALL=0
PART=""
while [[ $# -gt 0 ]]; do
  case "$1" in
    --skip-install)
      SKIP_INSTALL=1
      ;;
    fast|rust)
      PART="$1"
      if [[ $# -gt 1 ]]; then
        echo "$USAGE" >&2
        exit 2
      fi
      ;;
    e2e)
      PART="$1"
      shift
      break
      ;;
    -h|--help)
      echo "$USAGE"
      exit 0
      ;;
    *)
      echo "Unknown argument: $1" >&2
      echo "$USAGE" >&2
      exit 2
      ;;
  esac
  shift
done

# Each part stands alone: .github/workflows/ci.yml runs them side by side, on machines of their own.

check_fast() {
  echo "==> Checking no polvo-bot references in Cargo.toml or package.json"
  if grep -rn "polvo-bot" Cargo.toml package.json; then
    echo "FAIL: Found polvo-bot reference in Cargo.toml or package.json" >&2
    exit 1
  fi
  echo "OK: No polvo-bot references"

  echo "==> Checking names for build phases"
  PHASE_NAMES="$(git ls-files apps scripts contracts .github | grep -iE 'phase[ _-]?[0-9]' || true)"
  PHASE_LINES="$(git grep -nIiE 'phase[ _-]?[0-9]' -- apps scripts contracts .github || true)"
  if [[ -n "$PHASE_NAMES$PHASE_LINES" ]]; then
    printf '%s\n%s\n' "$PHASE_NAMES" "$PHASE_LINES" >&2
    echo "FAIL: name things after what they do, not after a build phase (docs/archive may keep them)" >&2
    exit 1
  fi
  echo "OK: no build phase names"

  echo "==> Checking the direction of server dependencies"
  # Highest first. A module may use only the modules after it.
  MODULES="http workflows delegation message_queue turns runtime oauth proposals wiki spaces chat_folders extensions arms storage auth vendor sandbox events types config"
  SERVER_SRC="apps/server/src"
  if [[ "$(sed -n 's/^pub mod \(.*\);/\1/p' "$SERVER_SRC/lib.rs" | sort)" != "$(printf '%s\n' $MODULES | sort)" ]]; then
    echo "FAIL: MODULES in scripts/check.sh does not match $SERVER_SRC/lib.rs" >&2
    exit 1
  fi
  WRONG_WAY="$(
    HIGHER="\{"
    for module in $MODULES; do
      git grep --untracked -nE "crate::($HIGHER)" -- "$SERVER_SRC/$module" "$SERVER_SRC/$module.rs" || true
      HIGHER+="|$module([^a-z_]|\$)"
    done
  )"
  if [[ -n "$WRONG_WAY" ]]; then
    printf '%s\n' "$WRONG_WAY" >&2
    echo "FAIL: a module uses a higher one; pass what it needs in from main" >&2
    exit 1
  fi
  echo "OK: server dependencies go one way"

  echo "==> Checking host-sandbox feature is absent from polvo"
  TREE_FEATURES="$(cargo tree -p polvo -e features)"
  if printf '%s\n' "$TREE_FEATURES" | grep -n "host-sandbox"; then
    echo "FAIL: host-sandbox feature detected in cargo tree -p polvo -e features" >&2
    exit 1
  fi
  echo "OK: host-sandbox feature absent"

  echo "==> Checking sandcrab-guest crate is absent from polvo"
  TREE_DEPS="$(cargo tree -p polvo)"
  if printf '%s\n' "$TREE_DEPS" | grep -n "sandcrab-guest"; then
    echo "FAIL: sandcrab-guest crate detected in cargo tree -p polvo" >&2
    exit 1
  fi
  echo "OK: sandcrab-guest crate absent"

  echo "==> Checking Rust formatting"
  cargo fmt --all -- --check

  echo "==> Running cargo clippy -p polvo --all-targets"
  cargo clippy -p polvo --all-targets -- -D warnings

  echo "==> Running npm run test:unit"
  npm run test:unit
}

check_rust() {
  echo "==> Running cargo test -p polvo --no-fail-fast"
  cargo test -p polvo --no-fail-fast
}

check_e2e() {
  echo "==> Running npm run build"
  npm run build

  echo "==> Building polvo debug binary for browser tests"
  cargo build -p polvo

  echo "==> Running npm run test:e2e $*"
  npm run test:e2e -- "$@"
}

if [[ "$SKIP_INSTALL" -eq 0 && "$PART" != rust ]]; then
  echo "==> Running npm ci"
  npm ci
fi

if [[ -n "$PART" ]]; then
  "check_$PART" "$@"
else
  check_fast
  check_rust
  check_e2e
fi

echo "==> PASS: ${PART:-fast, rust, e2e}"
