#!/usr/bin/env bash
# Installs the diskpeek Linux release for x86_64.
# Usage: curl -fsSL .../install.sh | sh
#        VERSION=1.2.3 INSTALL_DIR="$HOME/bin" bash install.sh
set -eu

REPO="gabrielSantosLima/diskpeek"
VERSION="${1:-${VERSION:-latest}}"
INSTALL_DIR="${INSTALL_DIR:-$HOME/.local/bin}"

case "$(uname -m)" in
  x86_64 | amd64) ;;
  *)
    echo "Unsupported architecture: $(uname -m). Only x86_64 is supported for now." >&2
    exit 1
    ;;
esac

if [ -n "${BASE_URL:-}" ]; then
  BASE="$BASE_URL"
elif [ "$VERSION" = "latest" ]; then
  BASE="https://github.com/$REPO/releases/latest/download"
else
  BASE="https://github.com/$REPO/releases/download/v${VERSION#v}"
fi

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

fetch() {
  if command -v curl >/dev/null 2>&1; then
    curl -fsSL "$1" -o "$2"
  elif command -v wget >/dev/null 2>&1; then
    wget -qO "$2" "$1"
  else
    echo "curl or wget is required." >&2
    exit 1
  fi
}

echo "diskpeek installer"
echo "  repository: $REPO"
echo "  version:    $VERSION"

ASSET=""
for candidate in diskpeek-linux-x86_64.tar.gz diskpeek-x86_64-unknown-linux-gnu.tar.gz; do
  if fetch "$BASE/$candidate" "$tmp/$candidate" 2>/dev/null; then
    ASSET="$candidate"
    break
  fi
done
if [ -z "$ASSET" ]; then
  echo "No Linux asset found for $VERSION." >&2
  exit 1
fi
echo "  asset:      $ASSET"

if fetch "$BASE/$ASSET.sha256" "$tmp/$ASSET.sha256" 2>/dev/null; then
  expected="$(awk '{print $1}' "$tmp/$ASSET.sha256")"
  actual="$(sha256sum "$tmp/$ASSET" | awk '{print $1}')"
  if [ "$expected" != "$actual" ]; then
    echo "Checksum mismatch." >&2
    exit 1
  fi
  echo "Checksum OK."
else
  echo "Checksum file unavailable; skipping verification." >&2
fi

tar -xzf "$tmp/$ASSET" -C "$tmp"
install -d "$INSTALL_DIR"
install -m 0755 "$tmp/diskpeek" "$INSTALL_DIR/diskpeek"

echo "Installed $("$INSTALL_DIR/diskpeek" --version) to $INSTALL_DIR"
case ":$PATH:" in
  *":$INSTALL_DIR:"*) ;;
  *) echo "Add $INSTALL_DIR to PATH, for example: export PATH=\"$INSTALL_DIR:\$PATH\"" ;;
esac
