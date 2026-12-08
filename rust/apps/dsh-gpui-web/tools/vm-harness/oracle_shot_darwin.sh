#!/bin/bash
# oracle_shot.sh <DSH_HOME> <port> <out.png> [settle_ms]
# Boot the oracle web client for one home, screenshot it at 1440x900 in
# headless Chrome after the app settles, then stop the server.
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
HOME_DIR=$1; PORT=$2; OUT=$3; SETTLE=${4:-8000}
WT=$HOME/repos/dsh-wk/.env/wt
export PATH=/opt/homebrew/bin:$PATH DSH_HOME=$HOME_DIR
source "$HOME/.config/commandcode/env.sh"
LOG=${OUT%.png}.server.log
cd "$WT"
node --import tsx/esm apps/cli/src/bin.ts web --patch "$HOME/.config/commandcode/cordis.patch.yml" --no-open --port "$PORT" > "$LOG" 2>&1 &
SERVER=$!
trap 'kill $SERVER 2>/dev/null; pkill -f "web --patch .* --port $PORT" 2>/dev/null || true' EXIT
for i in $(seq 1 120); do
  URL=$(grep -ao "http://127.0.0.1:$PORT/[^ ]*token=[^ ]*" "$LOG" | head -1 || true)
  [ -n "$URL" ] && break; sleep 1
done
[ -n "$URL" ] || { echo "server did not print a URL"; tail -20 "$LOG"; exit 1; }
PW_REQUIRE=$WT/rust/apps/dsh-gpui-web/tools/package.json \
  node "$HERE/oracle_shot_darwin.mjs" "$URL" "$OUT" "$SETTLE"
grep -a "failed to import\|ERROR" "$LOG" | head -5 || true
