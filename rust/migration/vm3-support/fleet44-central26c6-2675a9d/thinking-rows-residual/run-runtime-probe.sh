#!/bin/bash
set -u
ART=/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet44-central26c6-2675a9d/thinking-rows-residual
BIN=/Users/devin/dsh-fleet44-runtime/dsh-gpui
LOCK=/tmp/dsh44-runtime-lock
LANE=thinking-rows-residual
LOGS="$ART/runtime"; mkdir -p "$LOGS"
: > "$LOGS/timestamps.log"
acquired=0
for i in $(seq 1 180); do
  if mkdir "$LOCK" 2>/dev/null; then
    printf 'lane=%s\npid=%s\nacquired=%s\n' "$LANE" "$$" "$(date -u +%Y-%m-%dT%H:%M:%SZ)" > "$LOCK/owner"
    echo "$(date -u +%Y-%m-%dT%H:%M:%SZ) lock acquired after_wait_seconds=$((i-1))" >> "$LOGS/timestamps.log"
    acquired=1
    break
  fi
  sleep 1
done
if [ "$acquired" != 1 ]; then
  echo lock_unavailable_after_180s > "$LOGS/runtime-status.txt"
  echo "$(date -u +%Y-%m-%dT%H:%M:%SZ) lock unavailable after 180s" >> "$LOGS/timestamps.log"
  exit 3
fi
TMPBASE=/tmp/dsh44-thinking-rows-residual
cleanup() {
  if [ -n "${GPUI_PID:-}" ] && kill -0 "$GPUI_PID" 2>/dev/null; then kill "$GPUI_PID" 2>/dev/null; sleep 1; kill -9 "$GPUI_PID" 2>/dev/null; fi
  if grep -q "lane=$LANE" "$LOCK/owner" 2>/dev/null; then rm -f "$LOCK/owner"; rmdir "$LOCK" 2>/dev/null || true; fi
  rm -rf "$TMPBASE-home" "$TMPBASE-dshhome" "$TMPBASE-instance" "$TMPBASE-user-data" "$TMPBASE-workspace"
  echo "$(date -u +%Y-%m-%dT%H:%M:%SZ) lock released and temp removed" >> "$LOGS/timestamps.log"
}
trap cleanup EXIT
rm -rf "$TMPBASE-home" "$TMPBASE-dshhome" "$TMPBASE-instance" "$TMPBASE-user-data" "$TMPBASE-workspace"
mkdir -p "$TMPBASE-home" "$TMPBASE-dshhome" "$TMPBASE-instance" "$TMPBASE-user-data" "$TMPBASE-workspace"
rm -f "$LOGS"/gpui-stdout.log "$LOGS"/gpui-stderr.log
cd "$TMPBASE-workspace" || exit 4
echo "$(date -u +%Y-%m-%dT%H:%M:%SZ) launch start" >> "$LOGS/timestamps.log"
HOME="$TMPBASE-home" \
DSH_HOME="$TMPBASE-dshhome" \
DSH_WORKSPACE="$TMPBASE-workspace" \
DSH_DESKTOP_INSTANCE_DIR="$TMPBASE-instance" \
DSH_DESKTOP_USER_DATA_DIR="$TMPBASE-user-data" \
  "$BIN" > "$LOGS/gpui-stdout.log" 2> "$LOGS/gpui-stderr.log" &
GPUI_PID=$!
echo "$GPUI_PID" > "$LOGS/gpui.pid"
echo "$(date -u +%Y-%m-%dT%H:%M:%SZ) launched pid=$GPUI_PID" >> "$LOGS/timestamps.log"
sleep 8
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
# Dismiss Preview Notice through its explicit keyboard contract: Tab focuses Continue, Enter/Space activates it.
swift "$ART/ui-driver.swift" key 48 >/dev/null 2>&1 || true
sleep 1
swift "$ART/ui-driver.swift" key 36 >/dev/null 2>&1 || true
sleep 4
shot 10-after-preview-continue
# Best-effort lane-surface probe: click the centered composer/hero input, type a
# deterministic long-streaming prompt, submit, and capture the running row during streaming.
GEOM=$(tr -d ' ' < "$LOGS/window-geometry.txt" 2>/dev/null | head -1)
X0=$(echo "$GEOM" | cut -d, -f1); Y0=$(echo "$GEOM" | cut -d, -f2); W=$(echo "$GEOM" | cut -d, -f3); H=$(echo "$GEOM" | cut -d, -f4)
case "$X0$Y0$W$H" in *[!0-9]*|"") X0=160; Y0=190; W=1280; H=820;; esac
CX=$((X0 + W / 2)); CY=$((Y0 + H * 52 / 100))
echo "$(date -u +%Y-%m-%dT%H:%M:%SZ) composer click x=$CX y=$CY" >> "$LOGS/timestamps.log"
swift "$ART/ui-driver.swift" click "$CX" "$CY" >/dev/null 2>&1 || true
sleep 1
swift "$ART/ui-driver.swift" type "Think briefly, then count from 1 to 120 with one number per line." >/dev/null 2>&1 || true
echo "$(date -u +%Y-%m-%dT%H:%M:%SZ) prompt typed" >> "$LOGS/timestamps.log"
swift "$ART/ui-driver.swift" key 36 >/dev/null 2>&1 || true
echo "$(date -u +%Y-%m-%dT%H:%M:%SZ) prompt submitted" >> "$LOGS/timestamps.log"
sleep 2
shot 20-streaming-2s
sleep 4
shot 21-streaming-6s
sleep 6
shot 22-streaming-12s
sleep 12
shot 23-streaming-24s
sleep 12
shot 30-settled
if kill -0 "$GPUI_PID" 2>/dev/null; then echo alive > "$LOGS/process-state.txt"; else echo died > "$LOGS/process-state.txt"; fi
echo "$(date -u +%Y-%m-%dT%H:%M:%SZ) probe complete" >> "$LOGS/timestamps.log"
