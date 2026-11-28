#!/bin/sh
# Exact visual acceptance capture commands for a locally built dsh-gpui binary.
# Usage: DSH_GPUI_BIN=/path/to/dsh-gpui ./capture-visual-acceptance.sh
# Requires an accessible macOS GUI session and accessibility permission for osascript.
set -eu
ART=/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/next-wave-f8938518b0/lane-results/stats-memory-visual-acceptance
BIN=${DSH_GPUI_BIN:-/tmp/dsh5-stats-memory-visual-acceptance-target/release/dsh-gpui}
PROFILE=/tmp/dsh5-gpui-visual-profile
if [ ! -x "$BIN" ]; then
  echo "missing executable: $BIN" >&2
  exit 2
fi
rm -rf "$PROFILE"
mkdir -p "$PROFILE"
DSH_DESKTOP_INSTANCE_DIR="$PROFILE" "$BIN" > "$ART/rust-gpui-launch.log" 2>&1 &
PID=$!
echo "$PID" > "$ART/rust-gpui.pid"
sleep 5
# The GPUI default is 1280x820; acceptance normalizes the same viewport as the oracle audit.
osascript <<OSA || true
tell application "System Events"
  tell first window of (first process whose unix id is $PID)
    set position to {0, 25}
    set size to {1440, 900}
  end tell
end tell
OSA
sleep 1
ps -o rss= -p "$PID" | tr -d ' ' > "$ART/rust-gpui-rss-initial-kib.txt"
screencapture -x -R0,25,1440,900 "$ART/rust-initial-1440x900.png" || true
kill "$PID" 2>/dev/null || true
wait "$PID" 2>/dev/null || true
printf 'captured %s\n' "$ART/rust-initial-1440x900.png"
