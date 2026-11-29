#!/bin/bash
set -u
ART='/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet44-central26c6-2675a9d/workspace-search-locale-residual'
LOCK=/tmp/dsh44-runtime-lock
TOKEN="lane=workspace-search-locale-residual pid=$$ acquired=$(date -u +%Y-%m-%dT%H:%M:%SZ)"
STATE_ROOT=/tmp/dsh44-wsl-runtime
INSTANCE=$STATE_ROOT/instance
USERDATA=$STATE_ROOT/user-data
mkdir -p "$ART/screenshots" "$ART/logs"
echo "wait_started_at=$(date -u +%Y-%m-%dT%H:%M:%SZ)" > "$ART/logs/runtime-capture.log"
acquired=0
for i in $(seq 1 1200); do
  if mkdir "$LOCK" 2>/dev/null; then acquired=1; printf '%s\n' "$TOKEN" > "$LOCK/owner"; echo "lock_acquired_at=$(date -u +%Y-%m-%dT%H:%M:%SZ)" >> "$ART/logs/runtime-capture.log"; break; fi
  sleep 0.5
done
if [ "$acquired" != 1 ]; then echo "lock_acquire_timeout_at=$(date -u +%Y-%m-%dT%H:%M:%SZ)" >> "$ART/logs/runtime-capture.log"; exit 2; fi
APP_PID=''
cleanup() {
  echo "cleanup_started_at=$(date -u +%Y-%m-%dT%H:%M:%SZ)" >> "$ART/logs/runtime-capture.log"
  if [ -n "$APP_PID" ] && kill -0 "$APP_PID" 2>/dev/null; then kill "$APP_PID" 2>/dev/null || true; for i in $(seq 1 30); do kill -0 "$APP_PID" 2>/dev/null || break; sleep 0.2; done; kill -9 "$APP_PID" 2>/dev/null || true; fi
  for hp in $(pgrep -f 'dsh desktop-host .*/tmp/dsh44-wsl-runtime/project' 2>/dev/null); do kill "$hp" 2>/dev/null || true; done
  if [ -f "$LOCK/owner" ] && [ "$(cat "$LOCK/owner" 2>/dev/null)" = "$TOKEN" ]; then rm -rf "$LOCK"; echo "lock_released_at=$(date -u +%Y-%m-%dT%H:%M:%SZ)" >> "$ART/logs/runtime-capture.log"; fi
}
trap cleanup EXIT
printf 'seed_started_at=%s\n' "$(date -u +%Y-%m-%dT%H:%M:%SZ)" >> "$ART/logs/runtime-capture.log"
python3 "$ART/seed-host.py" > "$ART/logs/seed-host.json" 2> "$ART/logs/seed-host.stderr.log"
seed_status=$?
echo "seed_status=$seed_status" >> "$ART/logs/runtime-capture.log"
echo "seed_finished_at=$(date -u +%Y-%m-%dT%H:%M:%SZ)" >> "$ART/logs/runtime-capture.log"
mkdir -p "$INSTANCE" "$USERDATA"
printf 'launch_timestamp=%s\n' "$(date -u +%Y-%m-%dT%H:%M:%SZ)" >> "$ART/logs/runtime-capture.log"
env HOME="$STATE_ROOT/home" DSH_HOME="$STATE_ROOT/home" DSH_DESKTOP_INSTANCE_DIR="$INSTANCE" DSH_DESKTOP_USER_DATA_DIR="$USERDATA" DSH_DESKTOP_RUNTIME_DIR="$STATE_ROOT/runtime" DSH_DESKTOP_PROJECT_DIR="$STATE_ROOT/project" DSH_PRIMARY_RUNTIME="$STATE_ROOT/runtime/runtime/primary-runtime" RUST_LOG=info /Users/devin/dsh-fleet44-runtime/dsh-gpui > "$ART/logs/dsh-gpui.stdout.log" 2> "$ART/logs/dsh-gpui.stderr.log" &
APP_PID=$!
echo "app_pid=$APP_PID" >> "$ART/logs/runtime-capture.log"
sleep 11
if ! kill -0 "$APP_PID" 2>/dev/null; then echo "app_exited_before_screenshot" >> "$ART/logs/runtime-capture.log"; exit 3; fi
osascript -e "tell application \"System Events\" to tell (first process whose unix id is $APP_PID) to set frontmost to true" >/dev/null 2>&1 || true
sleep 1
shot() { printf '%s_timestamp=%s\n' "$1" "$(date -u +%Y-%m-%dT%H:%M:%SZ)" >> "$ART/logs/runtime-capture.log"; /usr/sbin/screencapture -x "$ART/screenshots/$1.png" 2>>"$ART/logs/runtime-capture.log"; }
shot 00-initial
# Try to acknowledge the preview notice and open the workspace-files page. Each step is screenshoted
# rather than assumed; GPUI keybinding semantics for `secondary` are probed with ctrl then cmd.
osascript -e 'tell application "System Events" to key code 36' >/dev/null 2>&1 || true
sleep 1; shot 01-after-return
osascript -e 'tell application "System Events" to keystroke "f" using {control down, shift down}' >/dev/null 2>&1 || true
sleep 2; shot 02-after-ctrl-shift-f
osascript -e 'tell application "System Events" to keystroke "f" using {command down, shift down}' >/dev/null 2>&1 || true
sleep 2; shot 03-after-cmd-shift-f
# Accessibility introspection is evidence only; GPUI may expose little or nothing.
{
 echo "accessibility_probe_at=$(date -u +%Y-%m-%dT%H:%M:%SZ)"
 osascript -e "tell application \"System Events\" to tell (first process whose unix id is $APP_PID) to get name of every UI element of window 1" 2>&1 || true
 osascript -e "tell application \"System Events\" to tell (first process whose unix id is $APP_PID) to get {position, size} of window 1" 2>&1 || true
} > "$ART/logs/accessibility-probe.txt"
GEOM=$(osascript -e "tell application \"System Events\" to tell (first process whose unix id is $APP_PID) to get {position, size} of window 1" 2>/dev/null | tr -d ' ' || true)
echo "window_geometry=$GEOM" >> "$ART/logs/runtime-capture.log"
if [ -n "$GEOM" ]; then X=$(echo "$GEOM" | cut -d, -f1); Y=$(echo "$GEOM" | cut -d, -f2); W=$(echo "$GEOM" | cut -d, -f3); H=$(echo "$GEOM" | cut -d, -f4); case "$X$Y$W$H" in (*[!0-9]*|'') echo "window_geometry_parse_failed" >> "$ART/logs/runtime-capture.log";; (*) for s in 00-initial 01-after-return 02-after-ctrl-shift-f 03-after-cmd-shift-f; do sips -c "$H" "$W" --cropOffset "$Y" "$X" "$ART/screenshots/$s.png" --out "$ART/screenshots/$s-window.png" >/dev/null 2>>"$ART/logs/runtime-capture.log"; done;; esac; fi
printf 'post_processes:\n' >> "$ART/logs/runtime-capture.log"
ps -axo pid,ppid,comm,args | grep -E 'dsh44-wsl-runtime|dsh-fleet44-runtime/dsh-gpui' | grep -v grep >> "$ART/logs/runtime-capture.log" 2>&1 || true
exit 0
