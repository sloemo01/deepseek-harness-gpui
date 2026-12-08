#!/bin/bash
# host_probe.sh <home-dir>: rebuild only dsh-native (which hosts the runtime in-process), swap it into the
# home's app copy, launch, and list mount failures. GUI launch via cua.
DIR=$(cd "$1" && pwd)
cd ~/repos/dsh-wk/.env/wt/rust && CARGO_BUILD_JOBS=4 CARGO_TARGET_DIR=~/repos/dsh-wk/.env/target-release \
  cargo build --release --locked -p dsh-gpui-web --bin dsh-native 2>&1 | grep -E "^error|error\[" -A6 | head -30
cp ~/repos/dsh-wk/.env/target-release/release/dsh-native "$DIR/DSH.app/Contents/MacOS/dsh-native"
codesign -f -s - "$DIR/DSH.app" 2>/dev/null
pkill -f "dsh-native"; pkill -f "Resources/dsh desktop-host"; sleep 1
: > "$DIR/profile/dsh-native.log"
echo '[{"size":[1440,900]},{"wait":40000}]' > "$DIR/replay.json"
"$HOME/bin/cua" "source $HOME/.config/commandcode/env.sh; $EXTRA_ENV DSH_LOG=info DSH_NATIVE_REPLAY='$DIR/replay.json' nohup '$DIR/DSH.app/Contents/MacOS/launch' > /dev/null 2>&1 &" >/dev/null
sleep 20
pkill -f "$DIR/DSH.app"; pkill -f "Resources/dsh desktop-host"
grep -a -E "mount plugin|did not activate|requires injected|cannot resolve product plugin" "$DIR/profile/dsh-native.log" \
  | sed -E 's/.*dsh::desktop[^ ]* //; s/\(\/Users[^)]*\)//g' | cut -c1-230 | sort -u
