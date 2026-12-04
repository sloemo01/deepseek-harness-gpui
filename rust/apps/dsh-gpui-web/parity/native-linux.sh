#!/bin/bash
# Run the native dsh-gpui app on a headless Linux display (Xvfb + lavapipe).
# Usage: native-linux.sh [screenshot.png]
set -e
export DISPLAY=${DISPLAY:-:99}
export MESA_VK_WSI_DEBUG=sw  # software present; the default path shows black under Xvfb
target=${CARGO_TARGET_DIR:-$(dirname "$0")/../../../target}/debug
pgrep -f "Xvfb $DISPLAY" >/dev/null || (Xvfb "$DISPLAY" -screen 0 1440x900x24 >/dev/null 2>&1 &)
sleep 1
pkill -f "$target/dsh-gpui" || true
(setsid nohup "$target/dsh-gpui" >"${NATIVE_LOG:-/tmp/dsh-gpui.log}" 2>&1 &)
sleep "${WAIT:-30}"
# Without a window manager the first map does not start the refresh loop; re-map the window.
window=$(xwininfo -root -tree | awk '/"DSH Local Build"/ {print $1; exit}')
xdotool windowunmap "$window"; sleep 1; xdotool windowmap "$window"; sleep 3
[ -n "$1" ] && import -window root "$1"
