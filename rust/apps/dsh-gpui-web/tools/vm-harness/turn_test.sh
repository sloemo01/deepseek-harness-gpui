#!/bin/bash
# turn_test.sh <home> <name>: packaged app; time to full-client yield; send a turn; Cmd+A/Cmd+N; Plugins.
DIR=$(cd "$1" && pwd); NAME=$2; cd ~/dsh-test; S=shots; C=/opt/homebrew/bin/cliclick
pkill -f "dsh-native"; pkill -f "Resources/dsh desktop-host"; sleep 1
[ -n "$KEEP" ] || { rm -rf "$DIR/DSH.app"; cp -c -R "$HOME/dsh-build/out/DSH.app" "$DIR/DSH.app"; }
: > "$DIR/profile/dsh-native.log"
echo '[{"size":[1440,900]},{"wait":180000}]' > "$DIR/replay.json"
T0=$(python3 -c 'import time;print(time.time())')
"$HOME/bin/cua" "source $HOME/.config/commandcode/env.sh; DSH_LOG=info DSH_NATIVE_REPLAY='$DIR/replay.json' nohup '$DIR/DSH.app/Contents/MacOS/launch' > /dev/null 2>&1 &" >/dev/null
for i in $(seq 1 300); do grep -qa "native shell yields" "$DIR/profile/dsh-native.log" && break; sleep 0.1; done
python3 -c "import time;print('yield after %.1fs (incl. ~1s relay)'%(time.time()-$T0))"
sleep 4
printf %s "${PROMPT:-Reply with exactly one word: pong}" > /tmp/turn_prompt.txt; "$HOME/bin/cua" "pbcopy < /tmp/turn_prompt.txt" >/dev/null
"$HOME/bin/cua" "$C c:938,979 w:300 kd:cmd t:a ku:cmd kp:delete w:200 kd:cmd t:v ku:cmd w:300 kp:return" >/dev/null
sleep ${TURN_WAIT:-25}; screencapture -x $S/$NAME-1-turn.png
"$HOME/bin/cua" "$C kd:cmd t:n ku:cmd" >/dev/null; sleep 2; screencapture -x $S/$NAME-2-cmdn.png
"$HOME/bin/cua" "$C c:144,332" >/dev/null; sleep 2; screencapture -x $S/$NAME-3-plugins.png
pkill -f "$DIR/DSH.app"; pkill -f "Resources/dsh desktop-host"
grep -a -iE "panic|turn failed|error" "$DIR/profile/dsh-native.log" | grep -v "mount plugin\|cannot resolve\|serviceVersion\|missing required" | cut -c1-200 | head -8
