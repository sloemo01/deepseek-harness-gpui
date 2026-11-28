#!/usr/bin/env bash
# Controlled light-use runtime capture for the real native GPUI executable.
# The script only automates OS input against the running product; it does not
# synthesize product UI. Process-tree RSS is sampled externally by the copied
# measure_process_tree_rss.py harness while these interactions run.
set -euo pipefail

BIN=${1:-/tmp/dsh13-runtime-target/debug/dsh-gpui}
OUT=${2:-light-use-214a7664}
WIDTH=${WIDTH:-1440}
HEIGHT=${HEIGHT:-900}
X=${X:-80}
Y=${Y:-170}
PROCESS_NAME=${PROCESS_NAME:-dsh-gpui}
DURATION_MS=${DURATION_MS:-20000}

mkdir -p "$OUT"
rm -f "$OUT"/*.png "$OUT"/memory-light.* "$OUT/interactions.json" "$OUT/measure.stdout.log" "$OUT/measure.stderr.log"

python3 "$(dirname "$0")/measure_process_tree_rss.py" \
  --command "[\"$BIN\"]" \
  --isolated-state \
  --duration-ms "$DURATION_MS" \
  --interval-ms 100 \
  --output-prefix "$OUT/memory-light" \
  >"$OUT/measure.stdout.log" 2>"$OUT/measure.stderr.log" &
MEASURE_PID=$!
cleanup() {
  if kill -0 "$MEASURE_PID" 2>/dev/null; then
    kill "$MEASURE_PID" 2>/dev/null || true
    wait "$MEASURE_PID" 2>/dev/null || true
  fi
}
trap cleanup EXIT

prepare_window() {
  osascript <<OSA >/dev/null
tell application "System Events"
  tell process "$PROCESS_NAME"
    set frontmost to true
    if (count of windows) is 0 then error "no windows"
    set position of window 1 to {$X, $Y}
    set size of window 1 to {$WIDTH, $HEIGHT}
  end tell
end tell
OSA
}

activate_window() {
  osascript <<OSA >/dev/null
tell application "System Events"
  tell process "$PROCESS_NAME"
    set frontmost to true
  end tell
end tell
OSA
}

capture() {
  local name=$1
  activate_window
  sleep 0.35
  screencapture -x "-R${X},${Y},${WIDTH},${HEIGHT}" "$OUT/$name.png"
}

click_global() {
  local x=$1
  local y=$2
  python3 - "$x" "$y" <<'PY'
import ctypes
import sys
x = float(sys.argv[1])
y = float(sys.argv[2])
cg = ctypes.CDLL('/System/Library/Frameworks/CoreGraphics.framework/CoreGraphics')
class CGPoint(ctypes.Structure):
    _fields_ = [('x', ctypes.c_double), ('y', ctypes.c_double)]
cg.CGEventCreateMouseEvent.restype = ctypes.c_void_p
cg.CGEventCreateMouseEvent.argtypes = [ctypes.c_void_p, ctypes.c_uint32, CGPoint, ctypes.c_uint32]
cg.CGEventPost.restype = None
cg.CGEventPost.argtypes = [ctypes.c_uint32, ctypes.c_void_p]
point = CGPoint(x, y)
for event_type in (1, 2):
    event = cg.CGEventCreateMouseEvent(None, event_type, point, 0)
    if not event:
        raise SystemExit('CGEventCreateMouseEvent failed; check accessibility permission')
    cg.CGEventPost(0, event)
PY
}

key_escape() {
  osascript <<'OSA' >/dev/null
tell application "System Events"
  key code 53
end tell
OSA
}

key_enter() {
  osascript <<'OSA' >/dev/null
tell application "System Events"
  key code 36
end tell
OSA
}

type_text() {
  local text=$1
  osascript <<OSA >/dev/null
tell application "System Events"
  keystroke "$text"
end tell
OSA
}

# Wait for the real window, then normalize only the viewport geometry.
for _ in $(seq 1 80); do
  if osascript -e "tell application \"System Events\" to exists process \"$PROCESS_NAME\"" 2>/dev/null | grep -q true; then
    break
  fi
  sleep 0.25
done
prepare_window
sleep 0.8
capture light-hero

# Composer focus/type/submission attempt. Coordinates are global screen
# coordinates derived from the normalized 1440x900 window at (80,170).
COMPOSER_X=${COMPOSER_X_OVERRIDE:-930}
COMPOSER_Y=${COMPOSER_Y_OVERRIDE:-665}
click_global "$COMPOSER_X" "$COMPOSER_Y"
sleep 0.25
type_text "Reply with a short markdown sample"
capture light-composer-filled
key_enter
sleep 1.5
capture light-composer-attempt

# Settings modal surface.
SETTINGS_X=$((X + 60))
SETTINGS_Y=$((Y + HEIGHT - 29))
click_global "$SETTINGS_X" "$SETTINGS_Y"
sleep 0.9
capture light-settings-open
key_escape
sleep 0.5

# Sidebar More menu surface.
MORE_X=${MORE_X_OVERRIDE:-132}
MORE_Y=${MORE_Y_OVERRIDE:-398}
click_global "$MORE_X" "$MORE_Y"
sleep 0.6
capture light-more-menu
key_escape
sleep 0.4

cat >"$OUT/interactions.json" <<JSON
{
  "schema": "dsh-light-use-interactions/v1",
  "binary": "$BIN",
  "viewport": {"x": $X, "y": $Y, "width": $WIDTH, "height": $HEIGHT},
  "memory_prefix": "memory-light",
  "captures": [
    {"surface": "hero", "path": "light-hero.png"},
    {"surface": "composer-filled", "path": "light-composer-filled.png", "click": {"x": $COMPOSER_X, "y": $COMPOSER_Y}, "typed": "Reply with a short markdown sample"},
    {"surface": "composer-attempt", "path": "light-composer-attempt.png", "key": "enter"},
    {"surface": "settings-open", "path": "light-settings-open.png", "click": {"x": $SETTINGS_X, "y": $SETTINGS_Y}},
    {"surface": "more-menu", "path": "light-more-menu.png", "click": {"x": $MORE_X, "y": $MORE_Y}}
  ]
}
JSON

wait "$MEASURE_PID"
trap - EXIT
printf 'captured light-use evidence in %s\n' "$OUT"
