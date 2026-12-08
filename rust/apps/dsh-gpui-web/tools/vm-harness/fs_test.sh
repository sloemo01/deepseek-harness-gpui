#!/bin/bash
# fs_test.sh <home> <name>: packaged app windowed vs native fullscreen.
DIR=$1; NAME=$2; S=shots-fs
pkill -f "dsh-native"; pkill -f "Resources/dsh desktop-host"; sleep 1
rm -rf "$DIR/DSH.app"; cp -c -R "$HOME/dsh-build/out/DSH.app" "$DIR/DSH.app"
: > "$DIR/profile/dsh-native.log"
echo '[{"size":[1440,900]},{"wait":120000}]' > "$DIR/replay.json"
"$HOME/bin/cua" "source $HOME/.config/commandcode/env.sh; DSH_LOG=info DSH_NATIVE_REPLAY='$DIR/replay.json' nohup '$DIR/DSH.app/Contents/MacOS/launch' > /dev/null 2>&1 &" >/dev/null
sleep 18
"$HOME/bin/cua" "/opt/homebrew/bin/cliclick c:1011,761" >/dev/null; sleep 1.5
screencapture -x $S/$NAME-windowed.png
"$HOME/bin/cua" "/opt/homebrew/bin/cliclick c:149,174" >/dev/null; sleep 4
screencapture -x $S/$NAME-fullscreen.png
"$HOME/bin/cua" "/opt/homebrew/bin/cliclick c:149,174" >/dev/null; sleep 4
screencapture -x $S/$NAME-restored.png
pkill -f "$DIR/DSH.app"; pkill -f "Resources/dsh desktop-host"
grep -a -E "plugin bridge: (mounting|full)" "$DIR/profile/dsh-native.log" | cut -c1-160
