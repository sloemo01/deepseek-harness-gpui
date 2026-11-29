#!/bin/bash
set -u
ART=/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet45-central028-94dca89/prompt-error-cancel-surface
BIN=/Users/devin/dsh-fleet45-runtime/dsh-gpui
LOCK=/tmp/dsh45-runtime-lock
LOGS="$ART/runtime"; mkdir -p "$LOGS"
TS() { date -u +%Y-%m-%dT%H:%M:%SZ; }
echo "$(TS) waiter started pid=$$" >> "$LOGS/timestamps.log"
deadline=$((SECONDS + 480))
while ! mkdir "$LOCK" 2>/dev/null; do
  if [ "$SECONDS" -ge "$deadline" ]; then
    echo "$(TS) lock wait deadline expired" >> "$LOGS/timestamps.log"
    exit 3
  fi
  sleep 0.1
done
printf 'lane=prompt-error-cancel-surface\npid=%s\nacquired_at=%s\n' "$$" "$(TS)" > "$LOCK/owner"
echo "$$" > "$LOCK/pid"
echo "$(TS) lock owned by measurement pid=$$" >> "$LOGS/timestamps.log"
GPUI_PID=
PROFILE=/tmp/dsh45-prompt-error-profile-$$
cleanup() {
  echo "$(TS) cleanup begin" >> "$LOGS/timestamps.log"
  if [ -n "$GPUI_PID" ] && kill -0 "$GPUI_PID" 2>/dev/null; then
    kill "$GPUI_PID" 2>/dev/null || true
    sleep 1
    kill -9 "$GPUI_PID" 2>/dev/null || true
  fi
  if [ -n "$GPUI_PID" ]; then
    for child in $(pgrep -P "$GPUI_PID" 2>/dev/null); do kill "$child" 2>/dev/null || true; done
  fi
  rm -rf "$PROFILE"
  if grep -q 'lane=prompt-error-cancel-surface' "$LOCK/owner" 2>/dev/null && grep -q "pid=$$" "$LOCK/owner" 2>/dev/null; then
    rm -f "$LOCK/owner" "$LOCK/pid"
    rmdir "$LOCK" 2>/dev/null || true
    echo "$(TS) lock released" >> "$LOGS/timestamps.log"
  else
    echo "$(TS) lock not released because owner changed" >> "$LOGS/timestamps.log"
  fi
}
trap cleanup EXIT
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
echo "window=$WINLINE" >> "$LOGS/timestamps.log"
if [ -n "$WINID" ]; then
  screencapture -x -l"$WINID" "$LOGS/00-launch.png" 2>/dev/null
else
  screencapture -x "$LOGS/00-launch.png" 2>/dev/null
fi
echo "$(TS) screenshot 00-launch winid=${WINID:-none}" >> "$LOGS/timestamps.log"
ps -o pid,ppid,stat,command -p "$GPUI_PID" > "$LOGS/process.txt" 2>&1 || true
pgrep -P "$GPUI_PID" > "$LOGS/children.txt" 2>/dev/null || true
if kill -0 "$GPUI_PID" 2>/dev/null; then echo alive > "$LOGS/process-state.txt"; else echo died > "$LOGS/process-state.txt"; fi
echo "$(TS) measurement complete" >> "$LOGS/timestamps.log"
