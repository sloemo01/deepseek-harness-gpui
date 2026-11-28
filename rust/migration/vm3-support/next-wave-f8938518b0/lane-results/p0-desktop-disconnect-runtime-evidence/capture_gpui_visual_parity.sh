#!/usr/bin/env bash
# Capture repeatable native GPUI visual-parity evidence on macOS.
# The harness intentionally uses the real application binary and OS windowing;
# it never synthesizes or hand-draws product UI.

set -euo pipefail

BIN=${1:-}
OUT=${2:-}
WIDTH=${WIDTH:-1440}
HEIGHT=${HEIGHT:-900}
X=${X:-80}
Y=${Y:-170}
PROCESS_NAME=${PROCESS_NAME:-dsh-gpui}

if [[ -z "$BIN" || -z "$OUT" ]]; then
  echo "usage: $0 <dsh-gpui-binary> <output-dir>" >&2
  exit 64
fi
if [[ ! -x "$BIN" ]]; then
  echo "binary is not executable: $BIN" >&2
  exit 65
fi
command -v screencapture >/dev/null || { echo "screencapture is unavailable" >&2; exit 66; }
command -v osascript >/dev/null || { echo "osascript is unavailable" >&2; exit 66; }

mkdir -p "$OUT"
LOG="$OUT/dsh-gpui.launch.log"
rm -f "$OUT"/*.png "$OUT/capture-manifest.json" "$LOG"
rm -rf "$OUT/instance"

# Keep the single-instance lock and any future profile state inside the
# evidence directory so a shared VM cannot leak one capture run into another.
DSH_DESKTOP_INSTANCE_DIR="$OUT/instance" "$BIN" >"$LOG" 2>&1 &
PID=$!
cleanup() {
  if kill -0 "$PID" 2>/dev/null; then
    kill "$PID" 2>/dev/null || true
    wait "$PID" 2>/dev/null || true
  fi
}
trap cleanup EXIT

for _ in $(seq 1 80); do
  if osascript -e "tell application \"System Events\" to exists process \"$PROCESS_NAME\"" 2>/dev/null | grep -q true; then
    break
  fi
  if ! kill -0 "$PID" 2>/dev/null; then
    echo "dsh-gpui exited before creating a process; see $LOG" >&2
    exit 70
  fi
  sleep 0.25
done

if ! osascript -e "tell application \"System Events\" to exists process \"$PROCESS_NAME\"" 2>/dev/null | grep -q true; then
  echo "dsh-gpui did not become a visible macOS process; see $LOG" >&2
  exit 70
fi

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
  sleep 0.5
  screencapture -x "-R${X},${Y},${WIDTH},${HEIGHT}" "$OUT/$name.png"
}

key_command_comma() {
  osascript <<'OSA' >/dev/null
tell application "System Events"
  keystroke "," using command down
end tell
OSA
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

# ctypes defaults foreign return values to c_int. On arm64 that truncates the
# CGEventRef pointer and a later CGEventPost segfaults, so keep the exact ABI
# explicit at this process boundary.
cg.CGEventCreateMouseEvent.restype = ctypes.c_void_p
cg.CGEventCreateMouseEvent.argtypes = [ctypes.c_void_p, ctypes.c_uint32, CGPoint, ctypes.c_uint32]
cg.CGEventPost.restype = None
cg.CGEventPost.argtypes = [ctypes.c_uint32, ctypes.c_void_p]

point = CGPoint(x, y)
# kCGEventLeftMouseDown = 1, kCGEventLeftMouseUp = 2, kCGMouseButtonLeft = 0
for event_type in (1, 2):
    event = cg.CGEventCreateMouseEvent(None, event_type, point, 0)
    if not event:
        raise SystemExit('CGEventCreateMouseEvent failed; check accessibility permission')
    cg.CGEventPost(0, event)
PY
}

prepare_window
sleep 1
capture hero

# The Settings row is the footer affordance in the left rail. Click the real
# control rather than relying on global keyboard focus in a shared VM.
SETTINGS_X=$((X + 42))
SETTINGS_Y=$((Y + HEIGHT - 28))
click_global "$SETTINGS_X" "$SETTINGS_Y"
sleep 1
capture settings-default

# In the oracle's centered 824×800 settings panel each nav row is 40 px tall
# with a 4 px gap. The current Rust composition incorrectly prepends Account,
# so select General one row above the Models coordinate before capturing it.
PANEL_X=$((X + (WIDTH - 824) / 2))
PANEL_Y=$((Y + (HEIGHT - 800) / 2))
NAV_X=$((PANEL_X + 48))
MODELS_Y=${MODELS_Y_OVERRIDE:-$((PANEL_Y + 158 + 20))}
GENERAL_Y=${GENERAL_Y_OVERRIDE:-$((MODELS_Y - 44))}
click_global "$NAV_X" "$GENERAL_Y"
sleep 0.7
capture settings-general

click_global "$NAV_X" "$MODELS_Y"
sleep 1
capture settings-models

key_escape
sleep 0.7

# Attempt the smallest transcript path: type a bounded prompt into the real
# composer and press Enter. This capture is explicitly an attempt; when the
# backend is unavailable the resulting error row is launch-blocking evidence,
# not a successful agent transcript.
# The current Rust shell incorrectly opens both right-side panes, compressing
# the center column to roughly x 280…520 inside the capture. Click the visible
# composer card in that actual center column; the mismatch itself remains
# visible in every capture instead of being normalized away.
COMPOSER_X=${COMPOSER_X_OVERRIDE:-$((X + 376))}
COMPOSER_Y=${COMPOSER_Y_OVERRIDE:-$((Y + 510))}
click_global "$COMPOSER_X" "$COMPOSER_Y"
sleep 0.3
type_text "Reply with a short markdown sample"
capture transcript-composer-filled
key_enter
sleep 2
capture transcript-attempt

cat >"$OUT/capture-manifest.json" <<JSON
{
  "harness": "rust/tools/capture_gpui_visual_parity.sh",
  "process": "$PROCESS_NAME",
  "binary": "$BIN",
  "pid": $PID,
  "viewport": { "width": $WIDTH, "height": $HEIGHT, "x": $X, "y": $Y },
  "captures": [
    { "surface": "hero", "path": "hero.png" },
    { "surface": "settings-default", "path": "settings-default.png" },
    { "surface": "settings-general", "path": "settings-general.png", "click": { "x": $NAV_X, "y": $GENERAL_Y } },
    { "surface": "settings-models", "path": "settings-models.png", "click": { "x": $NAV_X, "y": $MODELS_Y } },
    { "surface": "transcript-composer-filled", "path": "transcript-composer-filled.png", "click": { "x": $COMPOSER_X, "y": $COMPOSER_Y } },
    { "surface": "transcript-attempt", "path": "transcript-attempt.png", "click": { "x": $COMPOSER_X, "y": $COMPOSER_Y }, "note": "composer send attempt; backend availability determines whether this is a real transcript or blocking evidence" }
  ]
}
JSON

printf 'captured visual parity evidence in %s\n' "$OUT"
