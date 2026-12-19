#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

SKIP_INSTALL=0
for arg in "$@"; do
  case "$arg" in
    --skip-install)
      SKIP_INSTALL=1
      ;;
    -h|--help)
      echo "Usage: scripts/check.sh [--skip-install]"
      exit 0
      ;;
    *)
      echo "Unknown argument: $arg" >&2
      echo "Usage: scripts/check.sh [--skip-install]" >&2
      exit 2
      ;;
  esac
done

echo "==> Checking no polvo-bot references in Cargo.toml or package.json"
if grep -rn "polvo-bot" Cargo.toml package.json; then
  echo "FAIL: Found polvo-bot reference in Cargo.toml or package.json" >&2
  exit 1
fi
echo "OK: No polvo-bot references"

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

if [[ "$SKIP_INSTALL" -eq 0 ]]; then
  echo "==> Running npm ci"
  npm ci
else
  echo "==> Skipping npm ci (--skip-install)"
fi

echo "==> Running npm run build"
npm run build

echo "==> Checking Rust formatting"
cargo fmt --all -- --check

echo "==> Running cargo clippy -p polvo --all-targets"
cargo clippy -p polvo --all-targets

echo "==> Running cargo test -p polvo"
cargo test -p polvo

echo "==> Building polvo debug binary for browser tests"
cargo build -p polvo

echo "==> Running npm run test:unit"
npm run test:unit

echo "==> Running npm run test:e2e"
npm run test:e2e

echo ""
echo "========================================"
echo "PASS: Polvo v2 fixture gate"
echo "  - no polvo-bot in Cargo.toml/package.json"
echo "  - no host-sandbox feature in polvo"
echo "  - no sandcrab-guest crate in polvo"
if [[ "$SKIP_INSTALL" -eq 0 ]]; then
  echo "  - npm ci"
else
  echo "  - npm ci (skipped)"
fi
echo "  - npm run build"
echo "  - cargo fmt --all -- --check"
echo "  - cargo clippy -p polvo --all-targets"
echo "  - cargo test -p polvo"
echo "  - cargo build -p polvo"
echo "  - npm run test:unit"
echo "  - npm run test:e2e"
echo "========================================"
