#!/bin/bash
# terminal-lifecycle runtime driver. Assumes /tmp/dsh40-ui-lock is already held by this lane.
set -u
ART=/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet40-b94d86436/terminal-lifecycle
RUN=/tmp/dsh40-terminal-lifecycle-runtime
BIN=/Users/devin/dsh-fleet40-runtime/bin/dsh-gpui
HOST=/Users/devin/dsh-fleet40-runtime/bin/dsh
LOGS=$ART/logs
mkdir -p "$LOGS" "$ART/screenshots"
echo "$(date -u +%FT%TZ) runtime prepare" >> "$LOGS/timestamps.log"
rm -rf "$RUN"
mkdir -p "$RUN/home" "$RUN/instance" "$RUN/user-data" "$RUN/workspace"
# Reuse the already-materialized immutable legacy plugin payload by symlink;
# session/workspace/profile state stays isolated and the whole RUN tree is deleted afterwards.
if [ -d /Users/devin/.dsh/legacy-plugin-payload ]; then ln -s /Users/devin/.dsh/legacy-plugin-payload "$RUN/home/legacy-plugin-payload"; fi
if [ -f /Users/devin/.dsh/legacy-runtime-resolution-loader.mjs ]; then ln -s /Users/devin/.dsh/legacy-runtime-resolution-loader.mjs "$RUN/home/legacy-runtime-resolution-loader.mjs"; fi
cp "$ART/seed-settings.json" "$RUN/home/seed-settings.json"
mkdir -p "$RUN/home/profiles/desktop/desktop-backend" "$RUN/home/profiles/desktop/desktop-backend/workspace/records"
cp "$RUN/home/seed-settings.json" "$RUN/home/profiles/desktop/desktop-backend/settings.json"
wid=11111111-2222-4333-8444-555555555555
now=$(date -u +%FT%TZ)
cat > "$RUN/home/profiles/desktop/desktop-backend/workspace/records/$wid.json" <<EOF2
{"path":"$RUN/workspace","title":"terminal-lifecycle-isolated-workspace","sessionIds":[],"createdAt":"$now","updatedAt":"$now"}
EOF2
cat > "$RUN/home/profiles/desktop/desktop-backend/workspace/global.json" <<EOF2
{"initialized":true,"defaultWorkspaceId":"$wid","workspaceIds":["$wid"],"archivedSessionIds":[],"pinnedSessionIds":[]}
EOF2

GPUI_PID=""
cleanup() {
  echo "$(date -u +%FT%TZ) runtime cleanup begin" >> "$LOGS/timestamps.log"
  if [ -n "$GPUI_PID" ] && kill -0 "$GPUI_PID" 2>/dev/null; then
    kill "$GPUI_PID" 2>/dev/null
    sleep 1
    kill -9 "$GPUI_PID" 2>/dev/null
  fi
  if [ -f "$RUN/instance/terminal-client.json" ]; then cp "$RUN/instance/terminal-client.json" "$ART/terminal-client-runtime.json"; fi
  rm -rf "$RUN"
  rm -f /tmp/dsh40-ui-lock/owner 2>/dev/null
  rmdir /tmp/dsh40-ui-lock 2>/dev/null
  echo "$(date -u +%FT%TZ) runtime cleanup done; lock released" >> "$LOGS/timestamps.log"
}
trap cleanup EXIT

echo "$(date -u +%FT%TZ) launch binary=$BIN" >> "$LOGS/timestamps.log"
DSH_HOME="$RUN/home" HOME="$RUN/home" DSH_DESKTOP_INSTANCE_DIR="$RUN/instance" \
DSH_DESKTOP_USER_DATA_DIR="$RUN/user-data" DSH_DESKTOP_HOST="$HOST" \
DSH_RUNTIME_DIR=/Users/devin/dsh40-central-build DSH_INSTALL_DIR=/Users/devin/dsh40-central-build \
  "$BIN" > "$LOGS/gpui-stdout.log" 2> "$LOGS/gpui-stderr.log" &
GPUI_PID=$!
echo "$GPUI_PID" > "$ART/runtime-gpui.pid"
echo "$(date -u +%FT%TZ) launched pid=$GPUI_PID" >> "$LOGS/timestamps.log"
ready=no
for i in $(seq 1 80); do
  if grep -q 'backend Ready' "$LOGS/gpui-stderr.log" 2>/dev/null; then ready=yes; break; fi
  if ! kill -0 "$GPUI_PID" 2>/dev/null; then break; fi
  sleep 0.5
done
echo "$(date -u +%FT%TZ) backend_ready=$ready pid_alive=$(kill -0 "$GPUI_PID" 2>/dev/null && echo yes || echo no)" >> "$LOGS/timestamps.log"
printf 'backend_ready=%s\npid=%s\n' "$ready" "$GPUI_PID" > "$ART/runtime-state.txt"
screencapture -x "$ART/screenshots/00-backend-state.png" 2>/dev/null
echo "$(date -u +%FT%TZ) screenshot 00-backend-state.png" >> "$LOGS/timestamps.log"
if [ "$ready" = yes ]; then
  swift "$ART/ui-driver.swift" ctrlkey 50 >/dev/null 2>&1   # ctrl-backquote: New terminal
  sleep 2
  screencapture -x "$ART/screenshots/01-after-new-terminal.png" 2>/dev/null
  echo "$(date -u +%FT%TZ) screenshot 01-after-new-terminal.png" >> "$LOGS/timestamps.log"
  swift "$ART/ui-driver.swift" type 'printf lifecycle-probe\\n' >/dev/null 2>&1
  swift "$ART/ui-driver.swift" key 36 >/dev/null 2>&1
  sleep 1
  screencapture -x "$ART/screenshots/02-terminal-output.png" 2>/dev/null
  echo "$(date -u +%FT%TZ) screenshot 02-terminal-output.png" >> "$LOGS/timestamps.log"
  swift "$ART/ui-driver.swift" type 'exit' >/dev/null 2>&1
  swift "$ART/ui-driver.swift" key 36 >/dev/null 2>&1
  sleep 1
  screencapture -x "$ART/screenshots/03-terminal-exited.png" 2>/dev/null
  echo "$(date -u +%FT%TZ) screenshot 03-terminal-exited.png" >> "$LOGS/timestamps.log"
fi
if kill -0 "$GPUI_PID" 2>/dev/null; then echo process_alive=yes >> "$ART/runtime-state.txt"; else echo process_alive=no >> "$ART/runtime-state.txt"; fi
if grep -qi panic "$LOGS/gpui-stderr.log" 2>/dev/null; then echo panic=yes >> "$ART/runtime-state.txt"; else echo panic=no >> "$ART/runtime-state.txt"; fi
echo "done ready=$ready pid=$GPUI_PID"
