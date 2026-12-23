#!/bin/bash
# native_run.sh <home> <out.json> [seconds]: launch the packaged app in <home> under the g9 sandbox via cua,
# wait, copy the observer dump to <out.json>, and stop only this home's processes.
H=$(cd "$1" && pwd); OUT="$2"; SECS="${3:-40}"
rm -f "$H/g9-native-observe.json"; : > "$H/profile/dsh-native.log"
echo "[{\"size\":[1440,900]},{\"wait\":25000},{\"click\":[60,865]},{\"wait\":900},{\"click\":[82,741]},{\"wait\":3000},{\"shot\":\"g9-settings\"},{\"wait\":$(((SECS-29)*1000))}]" > "$H/replay.json"
"$HOME/bin/cua" "$G9_EXTRA_ENV G9_OUT='$H/g9-native-observe.json' DSH_LOG=info DSH_NATIVE_REPLAY='$H/replay.json' DSH_NATIVE_FRAME_DIR='$H/frames' nohup sandbox-exec -f $HOME/dsh-test/g9.sb '$H/DSH.app/Contents/MacOS/launch' > /dev/null 2>&1 &" >/dev/null
sleep "$SECS"
pkill -f "$H/DSH.app/Contents/MacOS/dsh-native"; pkill -f "$H/DSH.app/Contents/Resources/dsh desktop-host"; pkill -f "$H/DSH.app/Contents/Resources/runtime/bin/node"; pkill -f "$H/DSH.app/Contents/MacOS/../Resources/runtime/bin/node"; sleep 2
if [ -f "$H/g9-native-observe.json" ]; then cp "$H/g9-native-observe.json" "$OUT"; else echo "NO OBSERVER OUTPUT" >&2; exit 3; fi
