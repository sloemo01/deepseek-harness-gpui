#!/bin/bash
set -u
ART=/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet53-central6839-6839679/workspace-rows-icons-visual
LOCK=/tmp/dsh53-runtime-lock
TOKEN="${WRIV_LOCK_TOKEN:-lane=workspace-rows-icons-visual pid=$$ acquired=$(date -u +%Y-%m-%dT%H:%M:%SZ) token=$RANDOM}"
STATE_ROOT=/tmp/dsh53-wriv-seed
INSTANCE=$STATE_ROOT/instance
USERDATA=$STATE_ROOT/user-data
mkdir -p "$ART/screenshots" "$ART/logs" "$INSTANCE" "$USERDATA"
echo "wait_started_at=$(date -u +%Y-%m-%dT%H:%M:%SZ)" > "$ART/logs/runtime-capture.log"
if [ -f "$LOCK/owner" ] && [ "$(cat "$LOCK/owner" 2>/dev/null)" = "$TOKEN" ]; then
  echo "lock_preacquired_verified_at=$(date -u +%Y-%m-%dT%H:%M:%SZ)" >> "$ART/logs/runtime-capture.log"
elif mkdir "$LOCK" 2>/dev/null; then
  printf '%s\n' "$TOKEN" > "$LOCK/owner"
  echo "lock_acquired_at=$(date -u +%Y-%m-%dT%H:%M:%SZ)" >> "$ART/logs/runtime-capture.log"
else
  echo "lock_unavailable_at=$(date -u +%Y-%m-%dT%H:%M:%SZ)" >> "$ART/logs/runtime-capture.log"
  cat "$LOCK/owner" 2>/dev/null | sed 's/^/lock_owner=/' >> "$ART/logs/runtime-capture.log"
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
  for hp in $(pgrep -f 'dsh desktop-host .*/tmp/dsh53-wriv-seed/project' 2>/dev/null); do kill "$hp" 2>/dev/null || true; done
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
  /Users/devin/dsh-fleet53-runtime/dsh-gpui > "$ART/logs/dsh-gpui.stdout.log" 2> "$ART/logs/dsh-gpui.stderr.log" &
APP_PID=$!
echo "app_pid=$APP_PID" >> "$ART/logs/runtime-capture.log"
sleep 11
if ! kill -0 "$APP_PID" 2>/dev/null; then
  echo "app_exited_before_screenshot" >> "$ART/logs/runtime-capture.log"
  exit 3
fi
osascript -e "tell application \"System Events\" to tell (first process whose unix id is $APP_PID) to set frontmost to true" >/dev/null 2>&1 || true
sleep 1
printf 'screenshot_rest_timestamp=%s\n' "$(date -u +%Y-%m-%dT%H:%M:%SZ)" | tee -a "$ART/logs/runtime-capture.log"
/usr/sbin/screencapture -x "$ART/screenshots/rust-full-rest.png" 2>>"$ART/logs/runtime-capture.log"
GEOM=$(osascript -e "tell application \"System Events\" to tell (first process whose unix id is $APP_PID) to get {position, size} of window 1" 2>/dev/null | tr -d ' ' || true)
echo "window_geometry=$GEOM" >> "$ART/logs/runtime-capture.log"
if [ -n "$GEOM" ]; then
  X=$(echo "$GEOM" | cut -d, -f1); Y=$(echo "$GEOM" | cut -d, -f2); W=$(echo "$GEOM" | cut -d, -f3); H=$(echo "$GEOM" | cut -d, -f4)
  case "$X$Y$W$H" in (*[!0-9]*|'') echo "window_geometry_parse_failed" >> "$ART/logs/runtime-capture.log";; (*) sips -c "$H" "$W" --cropOffset "$Y" "$X" "$ART/screenshots/rust-full-rest.png" --out "$ART/screenshots/rust-window-rest.png" >/dev/null 2>>"$ART/logs/runtime-capture.log";; esac
  # Sweep the plausible workspace/session row positions because ordering and
  # chrome height can shift the first row by a few row heights. Each screenshot
  # is timestamped separately; static refs identify the expected row geometry.
  for spec in workspace:201 row225:225 row249:249 row273:273 row297:297 row333:333; do
    name=${spec%%:*}
    yy=${spec##*:}
    python3 "$ART/mousemove.py" $((X+115)) $((Y+yy)) >> "$ART/logs/runtime-capture.log" 2>&1 || true
    sleep 0.7
    printf 'screenshot_hover_%s_timestamp=%s\n' "$name" "$(date -u +%Y-%m-%dT%H:%M:%SZ)" | tee -a "$ART/logs/runtime-capture.log"
    /usr/sbin/screencapture -x "$ART/screenshots/rust-full-hover-$name.png" 2>>"$ART/logs/runtime-capture.log"
    sips -c "$H" "$W" --cropOffset "$Y" "$X" "$ART/screenshots/rust-full-hover-$name.png" --out "$ART/screenshots/rust-window-hover-$name.png" >/dev/null 2>>"$ART/logs/runtime-capture.log" || true
  done
fi
printf 'post_processes:\n' >> "$ART/logs/runtime-capture.log"
ps -axo pid,ppid,comm,args | grep -E 'dsh53-wriv-seed|dsh-fleet53-runtime/dsh-gpui' | grep -v grep >> "$ART/logs/runtime-capture.log" 2>&1 || true
exit 0
