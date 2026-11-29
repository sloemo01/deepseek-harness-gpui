#!/bin/bash
# rss-sampler.sh <pid> <outfile> [interval_sec]
# Timestamped RSS samples (KB) for a process tree rooted at <pid>, plus total.
# Writes TSV lines: epoch_iso  epoch_s  pid|TREE  rss_kb  comm
PID="$1"
OUT="$2"
IV="${3:-2}"

tree_pids() {
  local root="$1"
  echo "$root"
  local children
  children=$(pgrep -P "$root" 2>/dev/null)
  for c in $children; do
    tree_pids "$c"
  done
}

while kill -0 "$PID" 2>/dev/null; do
  ts=$(date -u +%FT%TZ)
  ep=$(date +%s)
  total=0
  for p in $(tree_pids "$PID"); do
    line=$(ps -o rss=,comm= -p "$p" 2>/dev/null) || continue
    rss=$(echo "$line" | awk '{print $1}')
    comm=$(echo "$line" | awk '{print $2}')
    [ -z "$rss" ] && continue
    total=$((total + rss))
    echo -e "${ts}\t${ep}\t${p}\t${rss}\t${comm}" >> "$OUT"
  done
  echo -e "${ts}\t${ep}\tTREE\t${total}\ttotal" >> "$OUT"
  sleep "$IV"
done
echo "sampler done: process $PID exited at $(date -u +%FT%TZ)" >> "$OUT"
