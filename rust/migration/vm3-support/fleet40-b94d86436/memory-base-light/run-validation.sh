#!/bin/bash
# memory-base-light validation driver. Expects /tmp/dsh40-ui-lock ALREADY held by this lane.
set -u
ART=/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet40-b94d86436/memory-base-light
SHELL_BIN=/Users/devin/dsh-fleet40-runtime/bin/dsh-gpui
HOST_BIN=/Users/devin/dsh-fleet40-runtime/bin/dsh
ISOLATED=/tmp/dsh40-memlight-profile
rm -rf "$ISOLATED"; mkdir -p "$ISOLATED/home" "$ISOLATED/instance"

echo "$(date -u +%FT%TZ) run start" >> "$ART/timestamps.log"

# launch python gate in background: startup 30s, warmup 5s, quiescent 60s, light-use 75s
env HOME="$ISOLATED/home" python3 "$ART/memory_gate.py" \
  --shell "$SHELL_BIN" --host "$HOST_BIN" \
  --instance "$ISOLATED/instance" \
  --startup-secs 30 --warmup-secs 5 --measure-secs 60 --light-use-secs 75 \
  --out "$ART/measure-raw.json" > "$ART/gate-stdout.json" 2> "$ART/gate-stderr.log" &
GATE_PID=$!
echo "gate pid $GATE_PID" >> "$ART/timestamps.log"

# wait for the shell process to exist, capture its pid
sleep 4
GPUI_PID=$(pgrep -f "^$SHELL_BIN" | head -1)
echo "$(date -u +%FT%TZ) shell pid detected: $GPUI_PID" >> "$ART/timestamps.log"

# timeline: startup(30) + warmup(5) + quiescent(60) = light use begins ~95-100s after gate start
# at ~100s, drive light use for ~70s
sleep 88
echo "$(date -u +%FT%TZ) light-use driving start" >> "$ART/timestamps.log"

# identify OUR shell process: child of the python gate, exact binary path, started after gate
GPUI_PID=$(cat "$ART/shell.pid" 2>/dev/null)
echo "driving gpui pid guess: $GPUI_PID" >> "$ART/timestamps.log"
if [ -n "$GPUI_PID" ]; then
  osascript -e 'tell application "System Events" to tell (first process whose unix id is '"$GPUI_PID"') to set frontmost to true' >> "$ART/timestamps.log" 2>&1
  sleep 0.6
  osascript -e 'tell application "System Events" to tell (first process whose unix id is '"$GPUI_PID"') to get {position, size} of window 1' > "$ART/window-geometry.txt" 2>&1
  echo "geometry: $(cat "$ART/window-geometry.txt" 2>/dev/null)" >> "$ART/timestamps.log"
fi

# bring window to front, then click center of window area, type composer text, navigate
/tmp/dsh40-memlight-bin/ui-driver hover-grid 300 200 1100 750 8 15 > /dev/null 2>&1
/tmp/dsh40-memlight-bin/ui-driver click 640 700 > /dev/null 2>&1
sleep 0.5
/tmp/dsh40-memlight-bin/ui-driver type "hello memory validation light use probe" > /dev/null 2>&1
sleep 1
screencapture -x "$ART/light-use-composer.png" 2>/dev/null
echo "$(date -u +%FT%TZ) screenshot light-use-composer.png" >> "$ART/timestamps.log"
# keyboard navigation: cmd+, settings open/close is app dependent; use escape and sidebar clicks
/tmp/dsh40-memlight-bin/ui-driver click 100 400 > /dev/null 2>&1
sleep 1.2
/tmp/dsh40-memlight-bin/ui-driver click 100 300 > /dev/null 2>&1
sleep 1.2
/tmp/dsh40-memlight-bin/ui-driver click 1200 100 > /dev/null 2>&1
sleep 1.2
/tmp/dsh40-memlight-bin/ui-driver hover-grid 300 200 1100 750 8 15 > /dev/null 2>&1
screencapture -x "$ART/light-use-end.png" 2>/dev/null
echo "$(date -u +%FT%TZ) light-use driving end" >> "$ART/timestamps.log"

# wait for gate completion
wait "$GATE_PID"
echo "$(date -u +%FT%TZ) gate finished" >> "$ART/timestamps.log"
cat "$ART/gate-stdout.json" 2>/dev/null
