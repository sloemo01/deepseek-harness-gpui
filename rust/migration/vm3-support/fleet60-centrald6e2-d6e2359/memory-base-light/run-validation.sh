#!/bin/bash
# memory-base-light fleet60 validation driver. The caller must already hold
# /tmp/dsh60-runtime-lock and must keep it until this script finishes.
set -u
ART=/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/memory-base-light
SHELL_BIN=/Users/devin/dsh-fleet60-runtime/dsh-gpui
HOST_BIN=/Users/devin/dsh-fleet60-runtime/dsh
ISOLATED=/tmp/dsh60-memlight-profile
DRIVER=/tmp/dsh60-memlight-ui-driver
rm -rf "$ISOLATED"
mkdir -p "$ISOLATED/home" "$ISOLATED/instance"
echo "$(date -u +%FT%TZ) run start" >> "$ART/timestamps.log"
ps -axo pid,ppid,rss,comm | egrep 'dsh-fleet60-runtime|dsh-gpui' | grep -v egrep > "$ART/pre-existing-dsh-processes.txt" 2>&1 || true

env HOME="$ISOLATED/home" python3 "$ART/memory_gate.py" \
  --shell "$SHELL_BIN" --host "$HOST_BIN" \
  --instance "$ISOLATED/instance" \
  --startup-secs 30 --warmup-secs 3 --measure-secs 30 --light-use-secs 30 \
  --out "$ART/measure-raw.json" > "$ART/gate-stdout.json" 2> "$ART/gate-stderr.log" &
GATE_PID=$!
echo "$(date -u +%FT%TZ) gate pid $GATE_PID" >> "$ART/timestamps.log"

sleep 4
GPUI_PID=$(cat "$ART/shell.pid" 2>/dev/null)
echo "$(date -u +%FT%TZ) shell pid detected: $GPUI_PID" >> "$ART/timestamps.log"

# startup(30)+warmup(3)+quiescent(30): light use starts about 63s after launch.
# The initial pid wait consumed about 4s; start driving at the beginning of the light-use window.
sleep 59
echo "$(date -u +%FT%TZ) light-use driving start" >> "$ART/timestamps.log"
if [ -n "$GPUI_PID" ]; then
  osascript -e 'tell application "System Events" to tell (first process whose unix id is '"$GPUI_PID"') to set frontmost to true' >> "$ART/timestamps.log" 2>&1
  sleep 0.5
  osascript -e 'tell application "System Events" to tell (first process whose unix id is '"$GPUI_PID"') to set position of window 1 to {160, 190}' >> "$ART/timestamps.log" 2>&1 || true
  osascript -e 'tell application "System Events" to tell (first process whose unix id is '"$GPUI_PID"') to set size of window 1 to {1280, 820}' >> "$ART/timestamps.log" 2>&1 || true
  sleep 0.5
  osascript -e 'tell application "System Events" to tell (first process whose unix id is '"$GPUI_PID"') to get {position, size} of window 1' > "$ART/window-geometry.txt" 2>&1
  echo "geometry: $(cat "$ART/window-geometry.txt" 2>/dev/null)" >> "$ART/timestamps.log"
fi

# Window coordinates after positioning above: screen rectangle x=160..1440 y=190..1010.
# Fresh profiles show the versioned welcome/preview notice. Attempt to dismiss it through
# its documented keyboard path (Tab focuses Continue; Enter activates it) before
# driving the underlying composer, then record whether that activation worked.
"$DRIVER" key 48 > /dev/null 2>&1 || true
sleep 0.4
"$DRIVER" key 36 > /dev/null 2>&1 || true
sleep 1.0
"$DRIVER" hover-grid 300 250 1350 930 7 12 > /dev/null 2>&1 || true
"$DRIVER" click 640 850 > /dev/null 2>&1 || true
sleep 0.5
"$DRIVER" type "hello memory validation light use probe" > /dev/null 2>&1 || true
sleep 1
screencapture -x "$ART/light-use-composer.png" 2>/dev/null
echo "$(date -u +%FT%TZ) screenshot light-use-composer.png" >> "$ART/timestamps.log"
"$DRIVER" click 220 400 > /dev/null 2>&1 || true
sleep 1.0
"$DRIVER" click 220 300 > /dev/null 2>&1 || true
sleep 1.0
"$DRIVER" click 1360 230 > /dev/null 2>&1 || true
sleep 1.0
"$DRIVER" hover-grid 300 250 1350 930 7 12 > /dev/null 2>&1 || true
screencapture -x "$ART/light-use-end.png" 2>/dev/null
echo "$(date -u +%FT%TZ) light-use driving end" >> "$ART/timestamps.log"

wait "$GATE_PID"
GATE_RC=$?
echo "$(date -u +%FT%TZ) gate finished rc=$GATE_RC" >> "$ART/timestamps.log"
{
  echo "isolated_profile_kib=$(du -sk "$ISOLATED" 2>/dev/null | awk '{print $1}')"
  echo "dsh_home_kib=$(du -sk "$ISOLATED/home/.dsh" 2>/dev/null | awk '{print $1}')"
  echo "legacy_payload_kib=$(du -sk "$ISOLATED/home/.dsh/legacy-plugin-payload" 2>/dev/null | awk '{print $1}')"
  echo "npm_cache_kib=$(du -sk "$ISOLATED/home/.npm" 2>/dev/null | awk '{print $1}')"
  echo "legacy_payload_files=$(find "$ISOLATED/home/.dsh/legacy-plugin-payload" -type f 2>/dev/null | wc -l | tr -d ' ')"
} > "$ART/profile-size.txt"
find "$ISOLATED" -maxdepth 5 -type d -name node_modules -print > "$ART/profile-node-modules-dirs.txt" 2>/dev/null || true
cp "$ISOLATED/home/.dsh/legacy-plugin-payload/legacy-payload-materializer.config.json" "$ART/legacy-payload-materializer.config.json" 2>/dev/null || true
PAYLOAD_REPORT=$(find "$ISOLATED/home/.dsh/legacy-plugin-payload" -mindepth 2 -maxdepth 2 -name .dsh-payload-complete.json 2>/dev/null | head -1)
if [ -n "$PAYLOAD_REPORT" ]; then cp "$PAYLOAD_REPORT" "$ART/legacy-payload-complete.json" 2>/dev/null || true; fi
cp "$ISOLATED/instance/memory-rss-shell.log" "$ART/gpui-stderr.log" 2>/dev/null || true
rm -rf "$ISOLATED"
echo "$(date -u +%FT%TZ) isolated profile removed" >> "$ART/timestamps.log"
cat "$ART/gate-stdout.json" 2>/dev/null
exit "$GATE_RC"
