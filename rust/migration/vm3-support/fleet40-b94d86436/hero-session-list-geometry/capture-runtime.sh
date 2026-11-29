#!/bin/bash
set -u
ART=/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet40-b94d86436/hero-session-list-geometry
LOCK=/tmp/dsh40-ui-lock
TOKEN="hero-session-list-geometry $$ $(date -u +%Y-%m-%dT%H:%M:%SZ) $RANDOM"
STATE_ROOT=/tmp/dsh40-hslg-seed
INSTANCE=$STATE_ROOT/instance
USERDATA=$STATE_ROOT/user-data
mkdir -p "$ART/screenshots" "$ART/logs" "$INSTANCE" "$USERDATA"
echo "wait_started_at=$(date -u +%Y-%m-%dT%H:%M:%SZ)" > "$ART/logs/runtime-capture.log"
acquired=0
for i in $(seq 1 720); do
  if mkdir "$LOCK" 2>/dev/null; then
    acquired=1
    printf '%s\n' "$TOKEN" > "$LOCK/owner"
    echo "lock_acquired_at=$(date -u +%Y-%m-%dT%H:%M:%SZ)" >> "$ART/logs/runtime-capture.log"
    break
  fi
  sleep 0.5
done
if [ "$acquired" != 1 ]; then
  echo "lock_acquire_timeout_at=$(date -u +%Y-%m-%dT%H:%M:%SZ)" >> "$ART/logs/runtime-capture.log"
  exit 2
fi
APP_PID=''
cleanup() {
  echo "cleanup_started_at=$(date -u +%Y-%m-%dT%H:%M:%SZ)" >> "$ART/logs/runtime-capture.log"
  if [ -n "$APP_PID" ] && kill -0 "$APP_PID" 2>/dev/null; then
    kill "$APP_PID" 2>/dev/null || true
    for i in $(seq 1 30); do kill -0 "$APP_PID" 2>/dev/null || break; sleep 0.2; done
    kill -9 "$APP_PID" 2>/dev/null || true
  fi
  # Only clean the Host child belonging to this isolated project. Never touch other lanes.
  for hp in $(pgrep -f 'dsh desktop-host .*/tmp/dsh40-hslg-seed/project' 2>/dev/null); do kill "$hp" 2>/dev/null || true; done
  if [ -f "$LOCK/owner" ] && [ "$(cat "$LOCK/owner" 2>/dev/null)" = "$TOKEN" ]; then
    rm -rf "$LOCK"
    echo "lock_released_at=$(date -u +%Y-%m-%dT%H:%M:%SZ)" >> "$ART/logs/runtime-capture.log"
  fi
}
trap cleanup EXIT
printf 'launch_timestamp=%s\n' "$(date -u +%Y-%m-%dT%H:%M:%SZ)" | tee -a "$ART/logs/runtime-capture.log"
env \
  HOME="$STATE_ROOT/home" \
  DSH_HOME="$STATE_ROOT/home" \
  DSH_DESKTOP_INSTANCE_DIR="$INSTANCE" \
  DSH_DESKTOP_USER_DATA_DIR="$USERDATA" \
  DSH_DESKTOP_RUNTIME_DIR="$STATE_ROOT/runtime" \
  DSH_DESKTOP_PROJECT_DIR="$STATE_ROOT/project" \
  DSH_PRIMARY_RUNTIME="$STATE_ROOT/runtime/runtime/primary-runtime" \
  RUST_LOG=info \
  /Users/devin/dsh-fleet40-runtime/bin/dsh-gpui > "$ART/logs/dsh-gpui.stdout.log" 2> "$ART/logs/dsh-gpui.stderr.log" &
APP_PID=$!
echo "app_pid=$APP_PID" >> "$ART/logs/runtime-capture.log"
# Let the supervised Host boot and the workspace/session projections settle.
sleep 11
if ! kill -0 "$APP_PID" 2>/dev/null; then
  echo "app_exited_before_screenshot" >> "$ART/logs/runtime-capture.log"
  exit 3
fi
osascript -e "tell application \"System Events\" to tell (first process whose unix id is $APP_PID) to set frontmost to true" >/dev/null 2>&1 || true
sleep 1
printf 'screenshot_timestamp=%s\n' "$(date -u +%Y-%m-%dT%H:%M:%SZ)" | tee -a "$ART/logs/runtime-capture.log"
/usr/sbin/screencapture -x "$ART/screenshots/rust-full-start.png" 2>>"$ART/logs/runtime-capture.log"
GEOM=$(osascript -e "tell application \"System Events\" to tell (first process whose unix id is $APP_PID) to get {position, size} of window 1" 2>/dev/null | tr -d ' ' || true)
echo "window_geometry=$GEOM" >> "$ART/logs/runtime-capture.log"
if [ -n "$GEOM" ]; then
  X=$(echo "$GEOM" | cut -d, -f1); Y=$(echo "$GEOM" | cut -d, -f2); W=$(echo "$GEOM" | cut -d, -f3); H=$(echo "$GEOM" | cut -d, -f4)
  case "$X$Y$W$H" in (*[!0-9]*|'') echo "window_geometry_parse_failed" >> "$ART/logs/runtime-capture.log";; (*) sips -c "$H" "$W" --cropOffset "$Y" "$X" "$ART/screenshots/rust-full-start.png" --out "$ART/screenshots/rust-window-start.png" >/dev/null 2>>"$ART/logs/runtime-capture.log";; esac
fi
printf 'post_processes:\n' >> "$ART/logs/runtime-capture.log"
ps -axo pid,ppid,comm,args | grep -E 'dsh40-hslg-seed|dsh-fleet40-runtime/bin/dsh-gpui' | grep -v grep >> "$ART/logs/runtime-capture.log" 2>&1 || true
exit 0
