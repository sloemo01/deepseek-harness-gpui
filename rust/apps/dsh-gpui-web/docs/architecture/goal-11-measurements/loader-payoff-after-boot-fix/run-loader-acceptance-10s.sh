#!/bin/bash
set -u
APP=${APP:-/Users/devin/loader-acceptance-app/DSH.app}
BIN="$APP/Contents/MacOS/dsh-native"
OUT=${OUT:-/Users/devin/loader-acceptance-results-10s}
PY=/opt/homebrew/bin/python3.12
HARNESS=/Users/devin/loader-payoff-bench.py
mkdir -p "$OUT/logs"
kill_workers() {
  pids=$(ps -axo pid=,command= | awk '/runtime\/bin\/node/ && !/awk/ && !/soak-results/ {print $1}')
  if [ -n "$pids" ]; then kill $pids 2>/dev/null || true; sleep 1; fi
}
run_cell() {
  count=$1; mode=$2; label=$3; shift 3
  json="$OUT/count${count}-${label}.jsonl"; logs="$OUT/logs/count${count}-${label}"
  if [ -f "$json" ]; then echo "skip $label"; return 0; fi
  kill_workers
  echo "run count${count}-${label} $(date +%H:%M:%S)"
  "$PY" "$HARNESS" --binary "$BIN" --plugin-cohort "/Users/devin/loader-stores/count-$count" \
    --jsonl "$json" --log-dir "$logs" --load-mode "$mode" --runs 5 --settle-after-shell-ms 10000 "$@"
  rc=$?
  echo "done count${count}-${label} rc=$rc $(date +%H:%M:%S)"
  return $rc
}
run_probe() {
  count=$1; mode=$2; label=$3; shift 3
  json="$OUT/probe-count${count}-${label}.jsonl"; logs="$OUT/logs/probe-count${count}-${label}"
  if [ -f "$json" ]; then echo "skip probe-$label"; return 0; fi
  kill_workers
  echo "probe count${count}-${label} $(date +%H:%M:%S)"
  "$PY" "$HARNESS" --binary "$BIN" --plugin-cohort "/Users/devin/loader-stores/count-$count" \
    --jsonl "$json" --log-dir "$logs" --load-mode "$mode" --runs 1 --instrumented "$@"
  rc=$?
  echo "probe-done count${count}-${label} rc=$rc $(date +%H:%M:%S)"
  return $rc
}
failures=0
run_probe 20 classifier on || failures=$((failures+1))
run_probe 20 compat off-eager --invalidate-recordings-each-run || failures=$((failures+1))
run_cell 5 compat off-eager --invalidate-recordings-each-run || failures=$((failures+1))
run_cell 5 classifier on || failures=$((failures+1))
run_cell 20 classifier on || failures=$((failures+1))
run_cell 20 compat off-eager --invalidate-recordings-each-run || failures=$((failures+1))
kill_workers
echo "loader acceptance failures=$failures"
exit $failures
