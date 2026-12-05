#!/bin/sh
# Pre-handover check: the scripted native walk and the draw-list comparison.
#
#   pre-handover.sh [scenario.json ...]
#
# For each scenario (default: the frozen long session) the script serves a
# fresh copy of the frozen store on :3090, runs the steps in the WASM client
# in headless Chrome and in the native app, and compares the shaped-line
# dumps (DSH_DUMP_LINES on both targets) with compare-lines.py. Screenshots
# land in <out>/wasm and the native log in <out>/native.
#
# Workspace layout (DSH_WS, default ~/repos/dsh-wk/.env):
#   target/debug/dsh-web, target/debug/dsh-native   the debug builds
#   reference/store                                  the frozen store snapshot
#   profile-web/home/dsh-runtimes                    linked, not copied
#
# playwright-core must resolve beside wasm-drive.mjs (npm install
# playwright-core in this directory once). The native walk posts synthetic
# clicks, which only register while the native app is active; do not use the
# machine while it runs. NOW is fixed to the snapshot time on both targets.
set -eu

TOOLS=$(cd "$(dirname "$0")" && pwd)
WS=${DSH_WS:-$HOME/repos/dsh-wk/.env}
PORT=${PORT:-3090}
OUT=${OUT:-$WS/target/pre-handover}
LARGE="dsh-runtimes legacy-plugin-payload"
STORE="$WS/reference/store"
DEBUG="$WS/target/debug"

[ -d "$STORE" ] || { echo "no frozen store at $STORE"; exit 1; }
[ -x "$DEBUG/dsh-web" ] || { echo "no dsh-web at $DEBUG"; exit 1; }
[ -x "$DEBUG/dsh-native" ] || { echo "no dsh-native at $DEBUG"; exit 1; }

if [ ! -x "$TOOLS/native-click" ] || [ "$TOOLS/native-click.swift" -nt "$TOOLS/native-click" ]; then
  echo "compiling native-click.swift"
  swiftc -O "$TOOLS/native-click.swift" -o "$TOOLS/native-click"
fi

scenarios="$@"
[ $# -eq 0 ] && scenarios="$TOOLS/scenarios/frozen-long-session.json"

for scenario in $scenarios; do
  name=$(basename "$scenario" .json)
  out="$OUT/$name"
  rm -rf "$out"
  mkdir -p "$out/wasm" "$out/native"

  # A fresh copy of the frozen store, served on the port; runs never change
  # the snapshot.
  run="$out/run"
  mkdir -p "$run"
  cp -R "$STORE/web-backend" "$run/web-backend"
  cp -R "$STORE/home" "$run/home" 2>/dev/null || mkdir -p "$run/home"
  for entry in $LARGE; do
    [ -e "$WS/profile-web/home/$entry" ] && ln -s "$WS/profile-web/home/$entry" "$run/home/$entry"
  done

  pkill -f "dsh-web --port $PORT" 2>/dev/null || true
  sleep 1
  (DSH_HOME="$run/home" DSH_WEB_STATE_DIR="$run/web-backend" \
    nohup "$DEBUG/dsh-web" --port "$PORT" --dist "$WS/web-dist" \
    > "$run/dsh-web.log" 2>&1 &)
  i=0
  until grep -q 'token=' "$run/dsh-web.log" 2>/dev/null; do
    i=$((i + 1)); [ $i -gt 120 ] && { echo "dsh-web did not start; see $run/dsh-web.log"; exit 1; }
    sleep 1
  done
  umask 077
  grep -o "http://127.0.0.1:$PORT/?token=[^ ]*" "$run/dsh-web.log" | head -1 > "$run/entry-url"
  curl -s -D "$run/hdr.txt" -o /dev/null "$(cat "$run/entry-url")"
  grep -i '^set-cookie' "$run/hdr.txt" | head -1 | sed -E 's/^[Ss]et-[Cc]ookie: *//; s/;.*//' | tr -d '\r' > "$run/cookie"
  rm -f "$run/hdr.txt"
  NOW=$(cat "$STORE/NOW")

  # An optional {"size":[w,h]} first step sizes both targets' windows.
  size=$(python3 -c '
import json, sys
steps = json.load(open(sys.argv[1]))
size = steps[0].get("size") if steps else None
print(size[0], size[1]) if size else None
' "$scenario")
  width=${size% *}; height=${size#* }

  echo "== $name: wasm walk"
  envcmd="env FRAME=darwin DUMP=1 NOW=$NOW"
  [ -n "$width" ] && envcmd="$envcmd WIDTH=$width HEIGHT=$height"
  (cd "$TOOLS" && eval "$envcmd" node wasm-drive.mjs "$run/entry-url" "$scenario" "$out/wasm")

  echo "== $name: native walk"
  pkill -f "$DEBUG/dsh-native" 2>/dev/null || true
  sleep 1
  DSH_DUMP_LINES=1 \
    DSH_NATIVE_ATTACH_URL="http://127.0.0.1:$PORT" \
    DSH_NATIVE_ATTACH_COOKIE_FILE="$run/cookie" \
    nohup "$DEBUG/dsh-native" > "$out/native/log" 2>&1 &
  echo $! > "$run/native.pid"
  sleep 8

  # Content coordinates in the scenario are the window's logical points; the
  # window has no separate title bar, so its screen position is the origin.
  pos=$(osascript -e 'tell application "System Events" to tell (first process whose name contains "dsh-native") to get position of window 1' 2>/dev/null || echo "0, 0")
  ox=$(echo "$pos" | awk -F', ' '{print $1}')
  oy=$(echo "$pos" | awk -F', ' '{print $2}')
  if [ -n "$size" ]; then
    osascript -e "tell application \"System Events\" to tell (first process whose name contains \"dsh-native\") to set size of window 1 to {$width, $height}" 2>/dev/null || true
    sleep 1
  fi
  osascript -e 'tell application "System Events" to tell (first process whose name contains "dsh-native") to set frontmost to true' 2>/dev/null || true
  sleep 1

  NOW_STEPS=$(cat "$scenario")
  echo "$NOW_STEPS" | python3 -c '
import json, sys
for step in json.load(sys.stdin):
    for kind in step:
        v = step[kind]
        if kind in ("click", "hover", "scroll"):
            print(kind, *v)
        elif kind == "drag":
            print(kind, *v)
        elif kind in ("type", "key"):
            print(kind, json.dumps(v) if kind == "type" else v)
        elif kind == "wait":
            print("wait", v)
        elif kind == "shot":
            print("shot", v)
' | while read -r line; do
    kind=${line%% *}
    rest=${line#* }
    case "$kind" in
      click)  set -- $rest;  "$TOOLS/native-click" click  $((ox + $1)) $((oy + $2)) ;;
      hover)  set -- $rest;  "$TOOLS/native-click" move   $((ox + $1)) $((oy + $2)) ;;
      scroll) set -- $rest;  "$TOOLS/native-click" scroll $((ox + $1)) $((oy + $2)) "$3" ;;
      drag)   set -- $rest;  "$TOOLS/native-click" drag   $((ox + $1)) $((oy + $2)) $((ox + $3)) $((oy + $4)) ;;
      type)   text=$(echo "$rest" | python3 -c 'import json,sys; print(json.load(sys.stdin), end="")'); "$TOOLS/native-click" type "$text" ;;
      key)    "$TOOLS/native-click" key "$rest" ;;
      wait)   python3 -c "import time; time.sleep($rest / 1000)" ;;
      shot)   screencapture -x "$out/native/$rest.png" 2>/dev/null || true ;;
    esac
  done

  sleep 2
  kill "$(cat "$run/native.pid")" 2>/dev/null || true
  pkill -f "$DEBUG/dsh-native" 2>/dev/null || true
  pkill -f "dsh-web --port $PORT" 2>/dev/null || true

  grep "^SHAPED" "$out/native/log" > "$out/native/lines.txt" 2>/dev/null || true
  if [ ! -s "$out/native/lines.txt" ]; then
    echo "== $name: no shaped lines in the native log; the walk did not run"
    exit 1
  fi

  rm -rf "$run"

  echo "== $name: draw-list comparison"
  if python3 "$TOOLS/compare-lines.py" "$out/wasm/lines.txt" "$out/native/lines.txt" > "$out/compare.txt" 2>&1; then
    echo "== $name: PASS"; cat "$out/compare.txt"
  else
    echo "== $name: FAIL"; cat "$out/compare.txt"
    exit 1
  fi
done
