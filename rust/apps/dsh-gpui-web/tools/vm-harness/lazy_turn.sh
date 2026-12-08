#!/bin/bash
# lazy_turn.sh <home> <prompt> [turn-wait-ms] [--no-build]
# Launch the packaged app with a native replay that types <prompt> into the
# focused composer, presses Enter and waits. Frames land in <home>/frames.
# EXTRA_ENV passes extra environment variables, as in host_probe.sh. A fresh
# DSH_BENCH_NONCE per launch changes the composition fingerprint, forcing a cold
# boot: on a warm start nothing demands activation and the replay never starts.
DIR=$(cd "$1" && pwd)
PROMPT="$2"
WAIT=${3:-90000}
if [ "$4" != "--no-build" ]; then
  cd ~/repos/dsh-wk/.env/wt/rust && CARGO_BUILD_JOBS=4 CARGO_TARGET_DIR=~/repos/dsh-wk/.env/target-release \
    cargo build --release -p dsh-gpui-web --bin dsh-native 2>&1 | grep -E "^error|error\[" -A6 | head -30
  cp ~/repos/dsh-wk/.env/target-release/release/dsh-native "$DIR/DSH.app/Contents/MacOS/dsh-native"
  codesign -f -s - "$DIR/DSH.app" 2>/dev/null
fi
pkill -f "$DIR/DSH.app"; sleep 1
rm -rf "$DIR/frames"; mkdir -p "$DIR/frames"
: > "$DIR/profile/dsh-native.log"
python3 - "$DIR/replay.json" "$PROMPT" "$WAIT" <<'EOF'
import json, sys
path, prompt, wait = sys.argv[1], sys.argv[2], int(sys.argv[3])
json.dump([{"size": [1440, 900]}, {"wait": 12000}, {"shot": "ready"}, {"click": [860, 445]}, {"wait": 500},
           {"type": prompt}, {"shot": "typed"}, {"key": "enter"},
           {"wait": wait}, {"shot": "after"}], open(path, "w"))
EOF
"$HOME/bin/cua" "source $HOME/.config/commandcode/env.sh; DSH_BENCH_NONCE=$RANDOM $EXTRA_ENV DSH_LOG=info DSH_NATIVE_FRAME_DIR='$DIR/frames' DSH_NATIVE_REPLAY='$DIR/replay.json' nohup '$DIR/DSH.app/Contents/MacOS/launch' > /dev/null 2>&1 &" >/dev/null
sleep $(( WAIT / 1000 + 25 ))
pkill -f "$DIR/DSH.app"; pkill -f "Resources/dsh desktop-host"
ls "$DIR/frames"
