#!/bin/bash
# Round 2: corrected coordinates, warm isolated home, window-specific captures.
set -u
ART=/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet40-b94d86436/boot-paint-regression
BIN="$1"
LOCK=/tmp/dsh40-ui-lock
ISOLATED=/tmp/dsh40-boot-paint-profile
LOG=$ART/gpui-stderr2.log

mkdir -p "$ISOLATED/home" "$ISOLATED/instance"
echo "$(date -u +%FT%TZ) round2 launch start" >> "$ART/timestamps.log"
DSH_DESKTOP_INSTANCE_DIR="$ISOLATED/instance" \
HOME="$ISOLATED/home" \
  "$BIN" > "$ART/gpui-stdout2.log" 2> "$LOG" &
GPUI_PID=$!
echo "gpui round2 pid=$GPUI_PID" | tee "$ART/pid2.txt"

# rapid first-paint series
for i in 1 2 3; do
  ts=$(date -u +%FT%TZ)
  screencapture -x "$ART/r2-paint-early-$i.png" 2>/dev/null
  echo "$ts screenshot r2-paint-early-$i.png" >> "$ART/timestamps.log"
  sleep 0.3
done
sleep 4
ts=$(date -u +%FT%TZ)
screencapture -x "$ART/r2-settled.png"
echo "$ts screenshot r2-settled.png" >> "$ART/timestamps.log"

if ! kill -0 "$GPUI_PID" 2>/dev/null; then
  echo "PROCESS_DIED_EARLY round2" | tee "$ART/process-died2.txt"
  exit 4
fi

# window id + geometry
swift "$ART/winid.swift" "$GPUI_PID" > "$ART/r2-windows.txt" 2>&1
cat "$ART/r2-windows.txt"
osascript -e 'tell application "System Events" to tell (first process whose unix id is '"$GPUI_PID"') to get {position, size} of window 1' > "$ART/window-geometry2.txt" 2>&1
cat "$ART/window-geometry2.txt"
read wx wy ww wh < <(cat "$ART/window-geometry2.txt" | tr -d ',' | awk '{print $1, $2, $3, $4}')
echo "parsed geometry: x=$wx y=$wy w=$ww h=$wh" | tee -a "$ART/r2-windows.txt"
# fallback if parse failed
wx=${wx:-160}; wy=${wy:-190}; ww=${ww:-1280}; wh=${wh:-820}

# hover soak across the window interior
x0=$((wx + 20)); y0=$((wy + 20)); x1=$((wx + ww - 20)); y1=$((wy + wh - 20))
echo "$(date -u +%FT%TZ) round2 hover soak start region $x0,$y0-$x1,$y1" >> "$ART/timestamps.log"
swift "$ART/ui-driver.swift" hover-grid "$x0" "$y0" "$x1" "$y1" 10 30 > /dev/null 2>&1
ts=$(date -u +%FT%TZ)
screencapture -x "$ART/r2-after-hover.png"
echo "$ts screenshot r2-after-hover.png" >> "$ART/timestamps.log"

# click composer center and type
cxp=$((wx + ww / 2)); cyp=$((wy + wh * 58 / 100))
swift "$ART/ui-driver.swift" click "$cxp" "$cyp" > /dev/null 2>&1
sleep 0.5
swift "$ART/ui-driver.swift" type "boot paint soak probe" > /dev/null 2>&1
sleep 0.4
ts=$(date -u +%FT%TZ)
screencapture -x "$ART/r2-after-typing.png"
echo "$ts screenshot r2-after-typing.png (click at $cxp,$cyp)" >> "$ART/timestamps.log"

# click sidebar toggle (top strip, right end of sidebar ~ x+270 y+95 in real coords)
stx=$((wx + 262)); sty=$((wy + 24))
swift "$ART/ui-driver.swift" click "$stx" "$sty" > /dev/null 2>&1
sleep 0.7
ts=$(date -u +%FT%TZ)
screencapture -x "$ART/r2-after-toggle.png"
echo "$ts screenshot r2-after-toggle.png (click at $stx,$sty)" >> "$ART/timestamps.log"

# toggle back
swift "$ART/ui-driver.swift" click $((wx + 30)) $((wy + 24)) > /dev/null 2>&1
sleep 0.7
ts=$(date -u +%FT%TZ)
screencapture -x "$ART/r2-after-toggle-back.png"
echo "$ts screenshot r2-after-toggle-back.png" >> "$ART/timestamps.log"

# click New Session (sidebar, ~150px right, ~118px down)
nsx=$((wx + 150)); nsy=$((wy + 118))
swift "$ART/ui-driver.swift" click "$nsx" "$nsy" > /dev/null 2>&1
sleep 0.7
ts=$(date -u +%FT%TZ)
screencapture -x "$ART/r2-after-newsession.png"
echo "$ts screenshot r2-after-newsession.png (click at $nsx,$nsy)" >> "$ART/timestamps.log"

echo "$(date -u +%FT%TZ) round2 soak end" >> "$ART/timestamps.log"

if kill -0 "$GPUI_PID" 2>/dev/null; then
  echo "round2 process_alive_after_soak=yes" | tee -a "$ART/process-state.txt"
  kill "$GPUI_PID" 2>/dev/null; sleep 1; kill -9 "$GPUI_PID" 2>/dev/null
else
  echo "round2 process_alive_after_soak=no" | tee -a "$ART/process-state.txt"
fi
# kill any lingering host child of our isolated profile
pkill -f "boot-paint-profile" 2>/dev/null
if grep -qi "panic" "$LOG"; then
  echo "round2 panics_detected=yes" | tee -a "$ART/process-state.txt"
  grep -n -i "panic" "$LOG" | head -20 | tee -a "$ART/panics.txt"
else
  echo "round2 panics_detected=no" | tee -a "$ART/process-state.txt"
fi
echo "ROUND2_DONE"
