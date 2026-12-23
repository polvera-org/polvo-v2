#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

VERSION="$(awk -F '"' '/^version = / { print $2; exit }' Cargo.toml)"
OS="$(uname -s | tr '[:upper:]' '[:lower:]')"
ARCH="$(uname -m)"
case "$ARCH" in
  x86_64|amd64) ARCH="x86_64" ;;
  arm64|aarch64) ARCH="aarch64" ;;
esac
case "$OS" in
  darwin) PLATFORM="macos" ;;
  linux) PLATFORM="linux" ;;
  *)
    echo "Unsupported packaging host: $OS" >&2
    exit 1
    ;;
esac

NAME="polvo-${VERSION}-${PLATFORM}-${ARCH}"
OUT_DIR="$ROOT_DIR/dist/release"
STAGE="$OUT_DIR/$NAME"

if [[ "${SKIP_BUILD:-0}" != "1" ]]; then
  echo "==> Building web assets"
  npm run build
  echo "==> Building release binary"
  cargo build --release -p polvo
fi

if [[ ! -x "$ROOT_DIR/target/release/polvo" ]]; then
  echo "Release binary missing at target/release/polvo" >&2
  exit 1
fi
if [[ ! -f "$ROOT_DIR/apps/web/dist/index.html" ]]; then
  echo "Web assets missing at apps/web/dist/index.html" >&2
  exit 1
fi

rm -rf "$STAGE"
mkdir -p "$STAGE"
cp "$ROOT_DIR/target/release/polvo" "$STAGE/polvo"
cp "$ROOT_DIR/scripts/install.sh" "$STAGE/install.sh"
cp "$ROOT_DIR/scripts/uninstall.sh" "$STAGE/uninstall.sh"
cp "$ROOT_DIR/scripts/service.sh" "$STAGE/service.sh"
cp "$ROOT_DIR/docs/install.md" "$STAGE/INSTALL.md"
cp "$ROOT_DIR/README.md" "$STAGE/README.md"
cp "$ROOT_DIR/LICENSE" "$STAGE/LICENSE"
chmod +x "$STAGE/polvo" "$STAGE/install.sh" "$STAGE/uninstall.sh" "$STAGE/service.sh"

mkdir -p "$OUT_DIR"
tar -C "$OUT_DIR" -czf "$OUT_DIR/${NAME}.tar.gz" "$NAME"
cp "$OUT_DIR/${NAME}.tar.gz" "$OUT_DIR/polvo-${PLATFORM}-${ARCH}.tar.gz"
cp "$ROOT_DIR/install.sh" "$OUT_DIR/install.sh"
chmod +x "$OUT_DIR/install.sh"
echo "Wrote $OUT_DIR/${NAME}.tar.gz"
echo "Wrote $OUT_DIR/polvo-${PLATFORM}-${ARCH}.tar.gz"
