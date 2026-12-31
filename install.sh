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
  # It gives up when nothing answers, or when the download stands still for a minute. It prints the
  # HTTP status of the answer.
  if [ -n "${GITHUB_TOKEN:-}" ]; then
    curl -fsSL -w '%{http_code}' --connect-timeout 30 --speed-limit 1 --speed-time 60 \
      -H "Authorization: Bearer ${GITHUB_TOKEN}" \
      -H "Accept: application/octet-stream" \
      "$url" -o "$dest"
  else
    curl -fsSL -w '%{http_code}' --connect-timeout 30 --speed-limit 1 --speed-time 60 \
      "$url" -o "$dest"
  fi
}

# The download address of this machine's package in the newest release that has one.
newest_with_asset() {
  api="https://api.github.com/repos/${REPO}/releases?per_page=20"
  if [ -n "${GITHUB_TOKEN:-}" ]; then
    curl -fsSL -H "Authorization: Bearer ${GITHUB_TOKEN}" "$api"
  else
    curl -fsSL "$api"
  fi | grep -o "\"browser_download_url\": *\"[^\"]*/${asset}\"" | head -n 1 | cut -d '"' -f 4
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
  # A download that broke halfway leaves a part of the file: it is no package.
  status="$(download "$url" "$tarball")" || rm -f "$tarball"
  if [ ! -s "$tarball" ] && [ "$VERSION" = "latest" ]; then
    # A new release gets the package of each system when its build is done. Until this system's
    # is there, install the newest release that has it.
    url="$(newest_with_asset || true)"
    if [ -n "$url" ]; then
      echo "Could not get it from the latest release, which may not have this machine's package yet."
      echo "Downloading $url"
      status="$(download "$url" "$tarball")" || rm -f "$tarball"
    fi
  fi
  if [ ! -s "$tarball" ]; then
    echo "Could not download $asset." >&2
    # The release has no such file, or not yet. An arm that updates itself runs this script and tries
    # again after a 3.
    if [ "$status" = 404 ]; then
      exit 3
    fi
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
