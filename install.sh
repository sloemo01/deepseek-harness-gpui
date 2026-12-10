#!/bin/bash
# DeepSeek Harness GPUI installer — downloads the latest signed release and installs to /Applications.
# Usage: curl -fsSL https://raw.githubusercontent.com/sloemo01/deepseek-harness-gpui/claude/inspiring-dirac-t3bb9n/install.sh | bash
set -e

REPO="sloemo01/deepseek-harness-gpui"
APP_NAME="DSH.app"
TMP_DMG="$(mktemp -t dsh-install).dmg"
MOUNT_POINT=""

cleanup() {
  [ -n "$MOUNT_POINT" ] && hdiutil detach "$MOUNT_POINT" -quiet 2>/dev/null
  rm -f "$TMP_DMG"
}
trap cleanup EXIT

echo "→ Resolving latest release…"
URL=$(curl -fsSL "https://api.github.com/repos/$REPO/releases/latest" | grep '"browser_download_url"' | grep '\.dmg"' | head -1 | cut -d '"' -f 4)
if [ -z "$URL" ]; then
  echo "error: no DMG asset found in latest release" >&2
  exit 1
fi

echo "→ Downloading $(basename "$URL")…"
curl -fSL --progress-bar -o "$TMP_DMG" "$URL"

echo "→ Mounting…"
MOUNT_POINT=$(hdiutil attach "$TMP_DMG" -nobrowse -quiet | tail -1 | awk -F'\t' '{print $NF}' | xargs)
SRC_APP="$MOUNT_POINT/$APP_NAME"
if [ ! -d "$SRC_APP" ]; then
  SRC_APP=$(ls -d "$MOUNT_POINT"/*.app 2>/dev/null | head -1)
fi
if [ -z "$SRC_APP" ] || [ ! -d "$SRC_APP" ]; then
  echo "error: no .app found in DMG" >&2
  exit 1
fi

echo "→ Installing to /Applications (may ask for your password)…"
if [ -d "/Applications/$APP_NAME" ]; then
  rm -rf "/Applications/$APP_NAME" 2>/dev/null || sudo rm -rf "/Applications/$APP_NAME"
fi
cp -R "$SRC_APP" /Applications/ 2>/dev/null || sudo cp -R "$SRC_APP" /Applications/

echo "→ Stripping quarantine…"
xattr -dr com.apple.quarantine "/Applications/$APP_NAME" 2>/dev/null || true

echo "✓ Installed — launching DeepSeek Harness GPUI"
open "/Applications/$APP_NAME"
