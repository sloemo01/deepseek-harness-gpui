#!/bin/bash
# boot-paint-regression runtime validation driver.
# Usage: run-validation.sh <path-to-dsh-gpui-binary>
# Requires: manifest verified beforehand. Acquires /tmp/dsh40-ui-lock,
# launches the binary with isolated profile, captures first-paint and soak
# screenshots, drives hover/navigation via swift ui-driver.swift, checks panics.
set -u
ART=/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet40-b94d86436/boot-paint-regression
BIN="$1"
LOCK=/tmp/dsh40-ui-lock
ISOLATED=/tmp/dsh40-boot-paint-profile
LOG=$ART/gpui-stderr.log

rm -rf "$ISOLATED"; mkdir -p "$ISOLATED/home" "$ISOLATED/instance"
if [ "${LOCK_PREHELD:-0}" != "1" ]; then
  if ! mkdir "$LOCK" 2>/dev/null; then
    echo "LOCK_UNAVAILABLE another lane holds the UI lock" | tee "$ART/lock-failure.txt"
    exit 3
  fi
fi
echo "boot-paint-regression $$ $(date -u +%FT%TZ)" > "$LOCK/owner"
echo "$(date -u +%FT%TZ) lock acquired" >> "$ART/timestamps.log"

cleanup() {
  if [ -n "${GPUI_PID:-}" ] && kill -0 "$GPUI_PID" 2>/dev/null; then
    kill "$GPUI_PID" 2>/dev/null
    sleep 1
    kill -9 "$GPUI_PID" 2>/dev/null
  fi
  rmdir "$LOCK" 2>/dev/null
  echo "$(date -u +%FT%TZ) lock released" >> "$ART/timestamps.log"
}
trap cleanup EXIT

# verify binary identity
shasum -a 256 "$BIN" | tee "$ART/binary-sha256.txt"
stat -f "mtime=%Sm size=%z path=%N" "$BIN" | tee -a "$ART/binary-sha256.txt"

echo "$(date -u +%FT%TZ) launch start" >> "$ART/timestamps.log"
DSH_DESKTOP_INSTANCE_DIR="$ISOLATED/instance" \
HOME="$ISOLATED/home" \
  "$BIN" > "$ART/gpui-stdout.log" 2> "$LOG" &
GPUI_PID=$!
echo "gpui pid=$GPUI_PID" | tee "$ART/pid.txt"

# first-paint capture series: screenshot as fast as possible after launch
for i in 1 2 3 4 5; do
  ts=$(date -u +%FT%TZ)
  screencapture -x "$ART/paint-early-$i.png" 2>/dev/null
  echo "$ts screenshot paint-early-$i.png" >> "$ART/timestamps.log"
  sleep 0.4
done

# settled first paint
sleep 3
ts=$(date -u +%FT%TZ)
screencapture -x "$ART/first-paint-settled.png"
echo "$ts screenshot first-paint-settled.png" >> "$ART/timestamps.log"

if ! kill -0 "$GPUI_PID" 2>/dev/null; then
  echo "PROCESS_DIED_EARLY" | tee "$ART/process-died.txt"
  wait "$GPUI_PID"; echo "exit_code=$?" >> "$ART/process-died.txt"
  exit 4
fi

# find window geometry via AppleScript (System Events) best effort
osascript -e 'tell application "System Events" to tell (first process whose unix id is '"$GPUI_PID"') to get {position, size} of window 1' > "$ART/window-geometry.txt" 2>&1
echo "geometry: $(cat "$ART/window-geometry.txt" 2>/dev/null)"

# hover soak: sweep a grid over the central area of the screen
# screen is typically 1512x982 or larger on this VM; use generic inset region.
SWIFT_DIR="$ART/.swiftcache"; mkdir -p "$SWIFT_DIR"
echo "$(date -u +%FT%TZ) hover soak start" >> "$ART/timestamps.log"
swift "$ART/ui-driver.swift" hover-grid 300 200 1100 750 12 25 > /dev/null 2>&1
ts=$(date -u +%FT%TZ)
screencapture -x "$ART/after-hover-soak.png"
echo "$ts screenshot after-hover-soak.png" >> "$ART/timestamps.log"

# navigation soak: click sidebar toggle area (top-left region of window), then new session
# coordinates are best-effort for default 1280x820 centered window.
swift "$ART/ui-driver.swift" click 60 60 > /dev/null 2>&1
sleep 0.6
ts=$(date -u +%FT%TZ)
screencapture -x "$ART/after-toggle-click.png"
echo "$ts screenshot after-toggle-click.png" >> "$ART/timestamps.log"

swift "$ART/ui-driver.swift" click 120 140 > /dev/null 2>&1
sleep 0.6
ts=$(date -u +%FT%TZ)
screencapture -x "$ART/after-second-click.png"
echo "$ts screenshot after-second-click.png" >> "$ART/timestamps.log"

# keyboard: type into composer and press enter
swift "$ART/ui-driver.swift" type "hello boot paint soak" > /dev/null 2>&1
swift "$ART/ui-driver.swift" key 36 > /dev/null 2>&1
sleep 0.8
ts=$(date -u +%FT%TZ)
screencapture -x "$ART/after-typing.png"
echo "$ts screenshot after-typing.png" >> "$ART/timestamps.log"

echo "$(date -u +%FT%TZ) soak end" >> "$ART/timestamps.log"

# verdict inputs
if kill -0 "$GPUI_PID" 2>/dev/null; then
  echo "process_alive_after_soak=yes" | tee "$ART/process-state.txt"
else
  echo "process_alive_after_soak=no" | tee "$ART/process-state.txt"
fi
if grep -qi "panic" "$LOG"; then
  echo "panics_detected=yes" | tee -a "$ART/process-state.txt"
  grep -n -i "panic" "$LOG" | head -20 | tee "$ART/panics.txt"
else
  echo "panics_detected=no" | tee -a "$ART/process-state.txt"
fi
cp "$LOG" "$ART/gpui-stderr-snapshot.txt" 2>/dev/null
echo "VALIDATION_DRIVER_DONE"
