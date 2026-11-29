#!/bin/bash
set -u
ART=/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet40-b94d86436/thinking-rows-oracle
BIN=/Users/devin/dsh-fleet40-runtime/bin/dsh-gpui
LOCK=/tmp/dsh40-ui-lock
LOGS="$ART/runtime"; mkdir -p "$LOGS"
for i in $(seq 1 600); do
  if mkdir "$LOCK" 2>/dev/null; then
    echo thinking-rows-oracle $$ "$(date -u +%Y-%m-%dT%H:%M:%SZ)" > "$LOCK/owner"
    echo "$(date -u +%Y-%m-%dT%H:%M:%SZ) lock acquired after_wait=${i}" >> "$LOGS/timestamps.log"
    break
  fi
  sleep 1
done
if [ ! -d "$LOCK" ] || ! grep -q thinking-rows-oracle "$LOCK/owner" 2>/dev/null; then
  echo lock_unavailable > "$LOGS/runtime-status.txt"; exit 3
fi
cleanup() {
  if [ -n "${GPUI_PID:-}" ] && kill -0 "$GPUI_PID" 2>/dev/null; then kill "$GPUI_PID" 2>/dev/null; sleep 1; kill -9 "$GPUI_PID" 2>/dev/null; fi
  if grep -q thinking-rows-oracle "$LOCK/owner" 2>/dev/null; then rmdir "$LOCK" 2>/dev/null || true; fi
  echo "$(date -u +%Y-%m-%dT%H:%M:%SZ) lock released" >> "$LOGS/timestamps.log"
}
trap cleanup EXIT
rm -f "$LOGS"/gpui-stdout.log "$LOGS"/gpui-stderr.log
cd /tmp/dsh40-thinking-workspace || exit 4
echo "$(date -u +%Y-%m-%dT%H:%M:%SZ) launch start" >> "$LOGS/timestamps.log"
HOME=/tmp/dsh40-thinking-home \
DSH_HOME=/tmp/dsh40-thinking-dshhome \
DSH_WORKSPACE=/tmp/dsh40-thinking-workspace \
DSH_DESKTOP_INSTANCE_DIR=/tmp/dsh40-thinking-instance \
DSH_DESKTOP_USER_DATA_DIR=/tmp/dsh40-thinking-user-data \
  "$BIN" > "$LOGS/gpui-stdout.log" 2> "$LOGS/gpui-stderr.log" &
GPUI_PID=$!
echo "$GPUI_PID" > "$LOGS/gpui.pid"
echo "$(date -u +%Y-%m-%dT%H:%M:%SZ) launched pid=$GPUI_PID" >> "$LOGS/timestamps.log"
sleep 7
osascript -e 'tell application "System Events" to set frontmost of (first process whose unix id is '"$GPUI_PID"') to true' >/dev/null 2>&1 || true
osascript -e 'tell application "System Events" to tell (first process whose unix id is '"$GPUI_PID"') to get {position, size} of window 1' > "$LOGS/window-geometry.txt" 2>&1 || true
swift "$ART/window-info.swift" "$GPUI_PID" > "$LOGS/window-info.txt" 2>&1 || true
WINID=$(head -1 "$LOGS/window-info.txt" | cut -d, -f1)
shot() {
  local name="$1"
  if [ -n "$WINID" ]; then screencapture -x -l"$WINID" "$LOGS/$name.png" 2>/dev/null; else screencapture -x "$LOGS/$name.png" 2>/dev/null; fi
  echo "$(date -u +%Y-%m-%dT%H:%M:%SZ) screenshot $name winid=${WINID:-none}" >> "$LOGS/timestamps.log"
}
shot 00-launch
# Keep the app alive for interactive serialized driving. Periodic window-only
# screenshots let the validator inspect state without copying runtime state.
for n in 1 2 3 4 5 6 7 8 9 10 11 12; do
  sleep 10
  shot "periodic-$n"
  kill -0 "$GPUI_PID" 2>/dev/null || break
done
if kill -0 "$GPUI_PID" 2>/dev/null; then echo alive > "$LOGS/process-state.txt"; else echo died > "$LOGS/process-state.txt"; fi
