#!/bin/sh
set -eu
OUT=${OUT:-/Users/devin/session-scale10-results}
BIN=${BIN:-/Users/devin/loader-acceptance-app/DSH.app/Contents/MacOS/dsh-native}
mkdir -p "$OUT"
for count in 1 2 3 4 10 20; do
  cell="market10-s$count"
  /opt/homebrew/bin/python3.12 /Users/devin/session-scale-bench.py \
    --binary "$BIN" \
    --plugin-cohort "/Users/devin/session-scale10-stores/$cell" \
    --jsonl "$OUT/$cell.jsonl" \
    --log-dir "$OUT/$cell-logs" \
    --load-mode compat \
    --runs 5 \
    --settle-after-shell-ms 10000 \
    --max-observe-seconds 35
done
