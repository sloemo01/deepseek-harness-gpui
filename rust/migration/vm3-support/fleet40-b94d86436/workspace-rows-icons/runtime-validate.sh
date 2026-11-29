#!/bin/bash
# workspace-rows-icons runtime driver. Usage: runtime-validate.sh /path/to/dsh-gpui
# Uses /tmp/dsh40-ui-lock only while the GPUI window is launched/driven.
set -u
ART=/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet40-b94d86436/workspace-rows-icons
BIN="$1"
LOCK=/tmp/dsh40-ui-lock
ISO=/tmp/dsh40-workspace-rows-icons
LOG=$ART/runtime-gpui-stderr.log

rm -rf "$ISO"; mkdir -p "$ISO/home" "$ISO/instance" "$ISO/user-data" "$ISO/workspace"
if ! mkdir "$LOCK" 2>/dev/null; then
  echo "LOCK_UNAVAILABLE $(cat "$LOCK/owner" 2>/dev/null || echo unknown)" | tee "$ART/lock-failure.txt"
  exit 3
fi
echo "workspace-rows-icons $$ $(date -u +%FT%TZ)" > "$LOCK/owner"
echo "$(date -u +%FT%TZ) lock acquired" >> "$ART/runtime-timestamps.log"
cleanup() {
  if [ -n "${GPUI_PID:-}" ] && kill -0 "$GPUI_PID" 2>/dev/null; then
    kill "$GPUI_PID" 2>/dev/null
    sleep 1
    kill -9 "$GPUI_PID" 2>/dev/null
  fi
  rm -rf "$ISO"
  rmdir "$LOCK" 2>/dev/null
  echo "$(date -u +%FT%TZ) lock released" >> "$ART/runtime-timestamps.log"
}
trap cleanup EXIT

shasum -a 256 "$BIN" | tee "$ART/runtime-binary-sha256.txt"
stat -f "mtime_local=%Sm size=%z path=%N" "$BIN" | tee -a "$ART/runtime-binary-sha256.txt"
echo "$(date -u +%FT%TZ) launch start" >> "$ART/runtime-timestamps.log"
DSH_HOME="$ISO/home" \
HOME="$ISO/home" \
DSH_DESKTOP_INSTANCE_DIR="$ISO/instance" \
DSH_DESKTOP_USER_DATA_DIR="$ISO/user-data" \
  "$BIN" > "$ART/runtime-gpui-stdout.log" 2> "$LOG" &
GPUI_PID=$!
echo "gpui pid=$GPUI_PID" | tee "$ART/runtime-pid.txt"
sleep 5
if ! kill -0 "$GPUI_PID" 2>/dev/null; then
  echo "PROCESS_DIED_BEFORE_SCREENSHOT" | tee "$ART/runtime-process-state.txt"
  wait "$GPUI_PID"; echo "exit_code=$?" | tee -a "$ART/runtime-process-state.txt"
  exit 4
fi
ts=$(date -u +%FT%TZ)
screencapture -x "$ART/runtime-settled.png"
echo "$ts screenshot runtime-settled.png" >> "$ART/runtime-timestamps.log"
osascript -e 'tell application "System Events" to tell (first process whose unix id is '"$GPUI_PID"') to get {position, size} of window 1' > "$ART/runtime-window-geometry.txt" 2>&1 || true
echo "$(date -u +%FT%TZ) geometry $(cat "$ART/runtime-window-geometry.txt" 2>/dev/null)" >> "$ART/runtime-timestamps.log"

# Hover the first workspace row. Window position is captured as x,y; default row is
# approximately 285px below the window top on this shell. The exact capture is inspected afterward.
read wx wy ww wh <<EOF
$(cat "$ART/runtime-window-geometry.txt" 2>/dev/null | tr -d '{}' | tr ',' ' ' | awk '{print $1, $2, $3, $4}')
EOF
wx=${wx:-100}; wy=${wy:-100}
hx=$((wx + 120)); hy=$((wy + 285))
echo "$(date -u +%FT%TZ) hover workspace row at $hx,$hy" >> "$ART/runtime-timestamps.log"
swift "$ART/ui-driver.swift" mousemove "$hx" "$hy" >/dev/null 2>&1
sleep 1.0
ts=$(date -u +%FT%TZ)
screencapture -x "$ART/runtime-workspace-hover.png"
echo "$ts screenshot runtime-workspace-hover.png hover=$hx,$hy" >> "$ART/runtime-timestamps.log"

# Hover the first session row beneath it.
sy=$((hy + 35))
echo "$(date -u +%FT%TZ) hover session row at $hx,$sy" >> "$ART/runtime-timestamps.log"
swift "$ART/ui-driver.swift" mousemove "$hx" "$sy" >/dev/null 2>&1
sleep 1.0
ts=$(date -u +%FT%TZ)
screencapture -x "$ART/runtime-session-hover.png"
echo "$ts screenshot runtime-session-hover.png hover=$hx,$sy" >> "$ART/runtime-timestamps.log"

if kill -0 "$GPUI_PID" 2>/dev/null; then echo "process_alive_after_drive=yes" | tee "$ART/runtime-process-state.txt"; else echo "process_alive_after_drive=no" | tee "$ART/runtime-process-state.txt"; fi
if grep -qi panic "$LOG" 2>/dev/null; then echo "panics_detected=yes" | tee -a "$ART/runtime-process-state.txt"; else echo "panics_detected=no" | tee -a "$ART/runtime-process-state.txt"; fi
echo RUNTIME_DRIVER_DONE
