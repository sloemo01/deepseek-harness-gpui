#!/bin/sh
set -eu
OUT=/Users/devin/cold-followup-results/dyld-usage-text
mkdir -p "$OUT"
BIN=/Users/devin/loader-acceptance-app/DSH.app/Contents/MacOS/dsh-native
rm -f "$OUT/cold.txt" "$OUT/cold.err"
sudo -n dyld_usage -t 8 dsh-native > "$OUT/cold.txt" 2> "$OUT/cold.err" & tracer=$!
sleep 0.8
sudo -n /usr/sbin/purge >/dev/null 2>&1 || true
TMP=$(mktemp -d /tmp/dsh-dyld-usage-text.XXXXXX)
DSH_HOME="$TMP/home" DSH_WEB_STATE_DIR="$TMP/web-state" DSH_DESKTOP_USER_DATA_DIR="$TMP/user-data" \
DSH_DESKTOP_INSTANCE_DIR="$TMP/instance" DSH_DESKTOP_HOST=127.0.0.1 DSH_DESKTOP_RUNTIME_DIR="$TMP/runtime" \
DSH_RUNTIME_DIR="$TMP/runtime" "$BIN" --launch-trace-quit 20 >/dev/null 2>"$OUT/app.err" || true
wait "$tracer" || true
rm -rf "$TMP"
