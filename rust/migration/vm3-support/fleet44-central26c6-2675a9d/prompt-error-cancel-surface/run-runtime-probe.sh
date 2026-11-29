#!/bin/bash
set -u
ART=/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet44-central26c6-2675a9d/prompt-error-cancel-surface
BIN=/Users/devin/dsh-fleet44-runtime/dsh-gpui
LOCK=/tmp/dsh44-runtime-lock
LOGS="$ART/runtime"; mkdir -p "$LOGS"
TS() { date -u +%Y-%m-%dT%H:%M:%SZ; }
if [ ! -d "$LOCK" ]; then
  if ! mkdir "$LOCK" 2>/dev/null; then echo "$(TS) lock unavailable at script start" >> "$LOGS/timestamps.log"; exit 3; fi
fi
# The lane acquired this lock immediately before launching this script. Rewrite
# the owner to the long-lived measurement process as required.
printf 'lane=prompt-error-cancel-surface\npid=%s\nacquired=%s\n' "$$" "$(TS)" > "$LOCK/owner"
echo "$(TS) lock owned by measurement pid=$$" >> "$LOGS/timestamps.log"
GPUI_PID=
cleanup() {
  echo "$(TS) cleanup begin" >> "$LOGS/timestamps.log"
  if [ -n "$GPUI_PID" ] && kill -0 "$GPUI_PID" 2>/dev/null; then
    kill "$GPUI_PID" 2>/dev/null || true
    sleep 1
    kill -9 "$GPUI_PID" 2>/dev/null || true
  fi
  # Clean direct children left by the GUI process, then remove only our lock.
  if [ -n "$GPUI_PID" ]; then
    for child in $(pgrep -P "$GPUI_PID" 2>/dev/null); do kill "$child" 2>/dev/null || true; done
  fi
  if grep -q 'lane=prompt-error-cancel-surface' "$LOCK/owner" 2>/dev/null && grep -q "pid=$$" "$LOCK/owner" 2>/dev/null; then
    rm -f "$LOCK/owner"
    rmdir "$LOCK" 2>/dev/null || true
    echo "$(TS) lock released" >> "$LOGS/timestamps.log"
  else
    echo "$(TS) lock not released because owner changed" >> "$LOGS/timestamps.log"
  fi
}
trap cleanup EXIT
PROFILE=/tmp/dsh44-prompt-error-profile-$$
rm -rf "$PROFILE"
mkdir -p "$PROFILE/home" "$PROFILE/dsh-home" "$PROFILE/workspace" "$PROFILE/instance" "$PROFILE/user-data"
echo "$(TS) launch_prepare profile=$PROFILE" >> "$LOGS/timestamps.log"
HOME="$PROFILE/home" \
DSH_HOME="$PROFILE/dsh-home" \
DSH_WORKSPACE="$PROFILE/workspace" \
DSH_DESKTOP_INSTANCE_DIR="$PROFILE/instance" \
DSH_DESKTOP_USER_DATA_DIR="$PROFILE/user-data" \
  "$BIN" > "$LOGS/dsh-gpui.stdout.log" 2> "$LOGS/dsh-gpui.stderr.log" &
GPUI_PID=$!
echo "$GPUI_PID" > "$LOGS/gpui.pid"
echo "$(TS) launched pid=$GPUI_PID" >> "$LOGS/timestamps.log"
sleep 8
osascript -e 'tell application "System Events" to set frontmost of (first process whose unix id is '"$GPUI_PID"') to true' >/dev/null 2>&1 || true
swift "$ART/window-info.swift" "$GPUI_PID" > "$LOGS/window-info.txt" 2>&1 || true
WINLINE=$(head -1 "$LOGS/window-info.txt")
WINID=$(echo "$WINLINE" | cut -d, -f1)
WX=$(echo "$WINLINE" | cut -d, -f2 | cut -d. -f1)
WY=$(echo "$WINLINE" | cut -d, -f3 | cut -d. -f1)
WW=$(echo "$WINLINE" | cut -d, -f4 | cut -d. -f1)
WH=$(echo "$WINLINE" | cut -d, -f5 | cut -d. -f1)
echo "window=$WINLINE" >> "$LOGS/timestamps.log"
shot() {
  local name="$1"
  if [ -n "$WINID" ]; then screencapture -x -l"$WINID" "$LOGS/$name.png" 2>/dev/null; else screencapture -x "$LOGS/$name.png" 2>/dev/null; fi
  echo "$(TS) screenshot $name winid=${WINID:-none}" >> "$LOGS/timestamps.log"
}
shot 00-launch
# Create/select a session, type one probe prompt, submit it, and capture where
# the resulting failure is rendered. Coordinates derive from the window bounds.
if [ -n "$WX" ] && [ -n "$WW" ]; then
  NEWX=$((WX + 105)); NEWY=$((WY + 120))
  COMPX=$((WX + WW * 55 / 100)); COMPY=$((WY + WH - 105))
  echo "$(TS) click new-session x=$NEWX y=$NEWY" >> "$LOGS/timestamps.log"
  swift "$ART/ui-driver.swift" click "$NEWX" "$NEWY" >/dev/null 2>&1 || true
  sleep 2
  echo "$(TS) click composer x=$COMPX y=$COMPY" >> "$LOGS/timestamps.log"
  swift "$ART/ui-driver.swift" click "$COMPX" "$COMPY" >/dev/null 2>&1 || true
  sleep 1
  swift "$ART/ui-driver.swift" type "PROMPT_ERROR_SURFACE_PROBE" >/dev/null 2>&1 || true
  echo "$(TS) typed probe" >> "$LOGS/timestamps.log"
  shot 01-typed
  swift "$ART/ui-driver.swift" key 36 >/dev/null 2>&1 || true
  echo "$(TS) submitted probe" >> "$LOGS/timestamps.log"
  sleep 8
  shot 02-after-submit
else
  echo "$(TS) window geometry unavailable; interaction skipped" >> "$LOGS/timestamps.log"
fi
ps -o pid,ppid,command -p "$GPUI_PID" > "$LOGS/process.txt" 2>&1 || true
pgrep -P "$GPUI_PID" > "$LOGS/children.txt" 2>/dev/null || true
if kill -0 "$GPUI_PID" 2>/dev/null; then echo alive > "$LOGS/process-state.txt"; else echo died > "$LOGS/process-state.txt"; fi
echo "$(TS) measurement complete" >> "$LOGS/timestamps.log"
