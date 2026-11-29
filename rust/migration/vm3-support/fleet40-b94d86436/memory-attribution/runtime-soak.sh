#!/bin/bash
# runtime-soak.sh — memory attribution soak for dsh-gpui at central commit.
# Must be run with the UI lock held. Args: <gpui-binary> <artifact-dir>
set -u
BIN="$1"
ART="$2"
DRIVER="$ART/ui-driver.swift"
ISO="$ART/isolated-profile"
SAMPLES="$ART/rss-samples.tsv"
LOG="$ART/soak-log.txt"

rm -rf "$ISO"
mkdir -p "$ISO"
: > "$SAMPLES"

echo "$(date -u +%FT%TZ) launching $BIN" | tee -a "$LOG"
shasum -a 256 "$BIN" | tee -a "$LOG"
stat -f 'binary mtime: %Sm' "$BIN" | tee -a "$LOG"

# Launch with isolated instance dir and DSH_HOME. Backend auto-resolves to the
# sibling dsh binary in the runtime bin dir; without one the shell still runs
# (launch.rs).
env DSH_DESKTOP_INSTANCE_DIR="$ISO/instance" \
    DSH_HOME="$ISO/home" \
    "$BIN" > "$ART/gpui-stdout.log" 2>&1 &
GPUI_PID=$!
echo "$(date -u +%FT%TZ) launched pid=$GPUI_PID" | tee -a "$LOG"
echo "$GPUI_PID" > "$ART/gpui.pid"

# Start sampler
"$ART/rss-sampler.sh" "$GPUI_PID" "$SAMPLES" 2 &
SAMPLER_PID=$!

sleep 8
echo "$(date -u +%FT%TZ) phase idle-baseline begin" | tee -a "$LOG"
echo "PHASE idle-baseline $(date -u +%FT%TZ)" >> "$SAMPLES"
sleep 32

# Locate window geometry for clicks: use cliclick-free CGEvent driver.
# Click composer center-bottom area of a 1280x820 window; we click at screen
# center-ish first to focus the window. Coordinates depend on screen; use
# AppleScript to get window position.
osascript -e 'tell application "System Events" to tell (first process whose unix id is '"$GPUI_PID"') to get {position, size} of window 1' > "$ART/window-geo.txt" 2>>"$LOG" || echo "no window geometry" >> "$LOG"
echo "window geometry: $(cat "$ART/window-geo.txt" 2>/dev/null)" | tee -a "$LOG"

# Parse geometry "x, y, w, h"
GEO=$(cat "$ART/window-geo.txt" 2>/dev/null | tr -d ' ')
WX=$(echo "$GEO" | cut -d, -f1)
WY=$(echo "$GEO" | cut -d, -f2)
WW=$(echo "$GEO" | cut -d, -f3)
WH=$(echo "$GEO" | cut -d, -f4)
if [ -z "${WX:-}" ] || [ -z "${WW:-}" ]; then
  WX=100; WY=100; WW=1280; WH=820
  echo "geometry fallback used" | tee -a "$LOG"
fi
CX=$((WX + WW / 2))
COMPOSER_Y=$((WY + WH - 120))
HERO_Y=$((WY + WH / 2 + 40))

echo "PHASE typing-soak $(date -u +%FT%TZ)" >> "$SAMPLES"
echo "$(date -u +%FT%TZ) phase typing-soak begin" | tee -a "$LOG"
# Click composer (hero position first since transcript blank) and type.
swift "$DRIVER" click "$CX" "$HERO_Y" >>"$LOG" 2>&1
sleep 1
for i in $(seq 1 10); do
  swift "$DRIVER" type "memory soak line $i abcdefghijklmnopqrstuvwxyz" >>"$LOG" 2>&1
  sleep 1
done

echo "PHASE send-soak $(date -u +%FT%TZ)" >> "$SAMPLES"
echo "$(date -u +%FT%TZ) phase send-soak begin" | tee -a "$LOG"
# Send 15 messages: type short text then Enter (keycode 36).
for i in $(seq 1 15); do
  swift "$DRIVER" click "$CX" "$COMPOSER_Y" >>"$LOG" 2>&1
  swift "$DRIVER" type "msg $i" >>"$LOG" 2>&1
  swift "$DRIVER" key 36 >>"$LOG" 2>&1
  sleep 2
done

echo "PHASE session-cycle $(date -u +%FT%TZ)" >> "$SAMPLES"
echo "$(date -u +%FT%TZ) phase session-cycle begin" | tee -a "$LOG"
# New session cycles: cmd+n is secondary-n? keybinding is secondary-n => ctrl/cmd+n.
# Use keyboard: keycode 45 is 'n'. We cannot easily chord with this driver;
# instead repeat send cycling which exercises the same retention paths.
for i in $(seq 1 10); do
  swift "$DRIVER" click "$CX" "$COMPOSER_Y" >>"$LOG" 2>&1
  swift "$DRIVER" type "cycle $i" >>"$LOG" 2>&1
  swift "$DRIVER" key 36 >>"$LOG" 2>&1
  sleep 1
done

echo "PHASE hover-soak $(date -u +%FT%TZ)" >> "$SAMPLES"
echo "$(date -u +%FT%TZ) phase hover-soak begin" | tee -a "$LOG"
swift "$DRIVER" hover-grid "$WX" "$WY" $((WX + WW)) $((WY + WH)) 6 30 >>"$LOG" 2>&1

echo "PHASE cooldown $(date -u +%FT%TZ)" >> "$SAMPLES"
echo "$(date -u +%FT%TZ) phase cooldown begin" | tee -a "$LOG"
sleep 30

echo "$(date -u +%FT%TZ) soak complete, quitting app" | tee -a "$LOG"
# Quit: cmd-q keychord is hard; send SIGTERM after sampling. GPUI apps handle
# close window; we use kill for measurement end.
kill "$GPUI_PID" 2>/dev/null
sleep 3
kill -9 "$GPUI_PID" 2>/dev/null
kill "$SAMPLER_PID" 2>/dev/null
echo "$(date -u +%FT%TZ) done" | tee -a "$LOG"
