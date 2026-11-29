#!/usr/bin/env bash
set -euo pipefail

REPO="seven0070/strix-suite"
VERSION="${STRIX_VERSION:-latest}"
INSTALL_DIR="${STRIX_INSTALL_DIR:-$HOME/.local/bin}"

mkdir -p "$INSTALL_DIR"

if [ "$VERSION" = "latest" ]; then
  BASE_URL="https://github.com/$REPO/releases/latest/download"
else
  BASE_URL="https://github.com/$REPO/releases/download/$VERSION"
fi

echo "[strix-suite] Downloading strix-box-linux-x86_64 to $INSTALL_DIR/strix-box ..."
curl -fsSL "$BASE_URL/strix-box-linux-x86_64" -o "$INSTALL_DIR/strix-box"
chmod +x "$INSTALL_DIR/strix-box"

if [ "${STRIX_DOCKER_SHIM:-0}" = "1" ]; then
  ln -sf "$INSTALL_DIR/strix-box" "$INSTALL_DIR/docker"
  echo "[strix-suite] Linked $INSTALL_DIR/docker -> strix-box"
fi

case ":$PATH:" in
  *":$INSTALL_DIR:"*) ;;
  *) echo "[strix-suite] Add $INSTALL_DIR to your PATH: export PATH=\"$INSTALL_DIR:\$PATH\"" ;;
esac

echo "[strix-suite] Done! Run: strix-box --help"
