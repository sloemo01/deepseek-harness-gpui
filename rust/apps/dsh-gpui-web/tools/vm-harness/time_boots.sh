#!/bin/bash
# time_boots.sh <home> <n>: alternate lazy-on and lazy-off boots until each has n
# measured runs; print the activation started->settled time of each.
H=$(cd "$1" && pwd); N=$2
on=0; off=0; tries=0
while { [ $on -lt $N ] || [ $off -lt $N ]; } && [ $tries -lt $((N * 5)) ]; do
  tries=$((tries + 1))
  if [ $on -le $off ]; then mode=on; env="RUST_LOG=debug DSH_BENCH_NONCE=$RANDOM"; else mode=off; env="RUST_LOG=debug DSH_BENCH_NONCE=$RANDOM DSH_NATIVE_LAZY_LOAD=off"; fi
  pkill -f "$H/DSH.app"; sleep 3
  : > "$H/profile/dsh-native.log"
  echo '[{"size":[1440,900]},{"wait":40000}]' > "$H/replay.json"
  "$HOME/bin/cua" "source $HOME/.config/commandcode/env.sh; $env DSH_LOG=info DSH_NATIVE_REPLAY='$H/replay.json' nohup '$H/DSH.app/Contents/MacOS/launch' > /dev/null 2>&1 &" >/dev/null
  sleep 14
  pkill -f "$H/DSH.app"
  ms=$(sed -E 's/\x1b\[[0-9;]*m//g' "$H/profile/dsh-native.log" | python3 -c '
import sys, re, datetime
t = {}
for line in sys.stdin:
    m = re.match(r"(\S+Z) .*profile boot: activation (started|settled)", line)
    if m: t[m.group(2)] = datetime.datetime.fromisoformat(m.group(1).replace("Z", "+00:00"))
print(round((t["settled"] - t["started"]).total_seconds() * 1000) if len(t) == 2 else "")')
  [ -z "$ms" ] && { echo "$mode: no activation (startup race)"; continue; }
  echo "$mode $ms"
  if [ $mode = on ]; then on=$((on + 1)); else off=$((off + 1)); fi
done
