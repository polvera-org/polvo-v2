#!/bin/sh
# Install the Polvo binary for this machine.
# Usage:
#   curl -fsSL https://github.com/polvera-org/polvo-v2/releases/latest/download/install.sh | sh
set -eu

REPO="${POLVO_REPO:-polvera-org/polvo-v2}"
PREFIX="${PREFIX:-$HOME/.local}"
VERSION="${POLVO_VERSION:-latest}"

need() {
  if ! command -v "$1" >/dev/null 2>&1; then
    echo "Polvo install needs $1." >&2
    exit 1
  fi
}

need curl
need tar
need uname
need mktemp

os="$(uname -s | tr '[:upper:]' '[:lower:]')"
arch="$(uname -m)"
case "$arch" in
  x86_64|amd64) arch="x86_64" ;;
  arm64|aarch64) arch="aarch64" ;;
esac

case "$os-$arch" in
  darwin-aarch64) asset="polvo-macos-aarch64.tar.gz" ;;
  linux-x86_64) asset="polvo-linux-x86_64.tar.gz" ;;
  *)
    echo "Polvo currently supports macOS Apple Silicon and Linux x86_64." >&2
    echo "This machine is ${os}/${arch}." >&2
    exit 1
    ;;
esac

download() {
  url="$1"
  dest="$2"
  if [ -n "${GITHUB_TOKEN:-}" ]; then
    curl -fsSL \
      -H "Authorization: Bearer ${GITHUB_TOKEN}" \
      -H "Accept: application/octet-stream" \
      "$url" -o "$dest"
  else
    curl -fsSL "$url" -o "$dest"
  fi
}

tmpdir="$(mktemp -d "${TMPDIR:-/tmp}/polvo-install-XXXXXX")"
cleanup() {
  rm -rf "$tmpdir"
}
trap cleanup EXIT

tarball="$tmpdir/$asset"
if [ -n "${POLVO_TARBALL:-}" ]; then
  cp "$POLVO_TARBALL" "$tarball"
else
  if [ "$VERSION" = "latest" ]; then
    url="https://github.com/${REPO}/releases/latest/download/${asset}"
  else
    case "$VERSION" in
      v*) tag="$VERSION" ;;
      *) tag="v${VERSION}" ;;
    esac
    url="https://github.com/${REPO}/releases/download/${tag}/${asset}"
  fi
  echo "Downloading $url"
  if ! download "$url" "$tarball"; then
    echo "Could not download $asset." >&2
    echo "A new release gets the package of each system when its build is done: try again later, or install the release before with: curl ... | POLVO_VERSION=<version> sh" >&2
    echo "If the repository is private, set GITHUB_TOKEN and retry." >&2
    exit 1
  fi
fi

tar -xzf "$tarball" -C "$tmpdir"
pkg_dir=""
for candidate in "$tmpdir"/*; do
  if [ -d "$candidate" ]; then
    pkg_dir="$candidate"
    break
  fi
done
if [ ! -x "$pkg_dir/install.sh" ]; then
  echo "Release tarball is missing install.sh." >&2
  exit 1
fi

PREFIX="$PREFIX" "$pkg_dir/install.sh"
