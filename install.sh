#!/bin/bash
# Downloads the latest release of DSH and installs it to /Applications.
# Usage: curl -fsSL https://raw.githubusercontent.com/sloemo01/deepseek-harness-gpui/gpui-rust-rewrite/install.sh | bash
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

step() { printf '\n\033[1;36m[%s/6]\033[0m %s\n' "$1" "$2"; }

spin() {
  # spinner while a pid runs: spin <pid> <label>
  local pid=$1 label=$2 i=0
  local chars='⠋⠙⠹⠸⠼⠴⠦⠧⠇⠏'
  while kill -0 "$pid" 2>/dev/null; do
    printf '\r  %s %s' "${chars:i++%10:1}" "$label"
    sleep 0.1
  done
  printf '\r  ✓ %s\n' "$label"
}

step 1 "Resolving latest release…"
URL=$(curl -fsSL "https://api.github.com/repos/$REPO/releases/latest" | grep '"browser_download_url"' | grep '\.dmg"' | head -1 | cut -d '"' -f 4)
if [ -z "$URL" ]; then
  echo "There is no download at the moment. How to build DSH yourself: https://github.com/$REPO#build-it-yourself" >&2
  exit 1
fi
echo "  $(basename "$URL")"

step 2 "Downloading DeepSeek Harness GPUI…"
# parallel ranged chunks: slow single-stream connections speed up 3-5x
CHUNKS=8
SIZE=$(curl -fsSI "$URL" | grep -i '^content-length:' | tail -1 | tr -d '\r' | awk '{print $2}')
if [ -n "$SIZE" ] && [ "$SIZE" -gt 10485760 ] 2>/dev/null; then
  PART_SIZE=$(( (SIZE + CHUNKS - 1) / CHUNKS ))
  PIDS=""
  for i in $(seq 0 $((CHUNKS - 1))); do
    START=$((i * PART_SIZE))
    END=$((START + PART_SIZE - 1))
    [ $END -ge $SIZE ] && END=$((SIZE - 1))
    curl -fsSL --range "$START-$END" -o "$TMP_DMG.part$i" "$URL" &
    PIDS="$PIDS $!"
  done
  # simple aggregate progress while parts download
  ALIVE=$CHUNKS
  while [ "$ALIVE" -gt 0 ]; do
    ALIVE=0
    for p in $PIDS; do kill -0 $p 2>/dev/null && ALIVE=$((ALIVE + 1)); done
    [ "$ALIVE" -eq 0 ] && break
    GOT=0
    for f in "$TMP_DMG".part*; do [ -f "$f" ] && GOT=$((GOT + $(stat -f%z "$f" 2>/dev/null || echo 0))); done
    PCT=$((GOT * 100 / SIZE))
    printf '\r  downloading… %s%%' "$PCT"
    sleep 1
  done
  FAIL=0
  for p in $PIDS; do wait $p || FAIL=1; done
  [ $FAIL -eq 1 ] && { echo "error: a chunk failed" >&2; exit 1; }
  for i in $(seq 0 $((CHUNKS - 1))); do cat "$TMP_DMG.part$i"; done > "$TMP_DMG"
  rm -f "$TMP_DMG".part*
  printf '\r  ✓ download complete (%s MB)          \n' $((SIZE / 1048576))
else
  curl -fSL --progress-bar -o "$TMP_DMG" "$URL"
  echo "  ✓ download complete"
fi

step 3 "Mounting image…"
MOUNT_POINT=$(hdiutil attach "$TMP_DMG" -nobrowse | grep '/Volumes/' | head -1 | sed 's|.*\(/Volumes/.*\)|\1|' | sed 's/ *$//')
SRC_APP="$MOUNT_POINT/$APP_NAME"
if [ ! -d "$SRC_APP" ]; then
  SRC_APP=$(ls -d "$MOUNT_POINT"/*.app 2>/dev/null | head -1)
fi
if [ -z "$SRC_APP" ] || [ ! -d "$SRC_APP" ]; then
  echo "error: no .app found in DMG" >&2
  exit 1
fi
echo "  ✓ mounted"

step 4 "Installing to /Applications…"
(
  if [ -d "/Applications/$APP_NAME" ]; then
    rm -rf "/Applications/$APP_NAME" 2>/dev/null || sudo rm -rf "/Applications/$APP_NAME"
  fi
  cp -R "$SRC_APP" /Applications/ 2>/dev/null || sudo cp -R "$SRC_APP" /Applications/
) &
COPY_PID=$!
spin $COPY_PID "copying app (this takes a moment)…"
wait $COPY_PID

step 5 "Stripping quarantine…"
xattr -dr com.apple.quarantine "/Applications/$APP_NAME" 2>/dev/null || true
echo "  ✓ done"

step 6 "Launching DeepSeek Harness GPUI"
open "/Applications/$APP_NAME"
printf '\n\033[1;32m✓ Installed and launched.\033[0m Next time, updating is this same command.\n\n'
