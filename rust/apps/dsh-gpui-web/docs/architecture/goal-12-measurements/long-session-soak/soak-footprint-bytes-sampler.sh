#!/bin/sh
out=/Users/devin/soak-results/footprint-bytes-samples.jsonl
sample_pid() {
  pid=$1
  /usr/bin/footprint -f bytes --swapped -p "$pid" 2>/dev/null | python3 -c '
import sys,re
text=sys.stdin.read()
m=re.search(r"Footprint: (\d+) B",text)
sw=sum(int(x) for x in re.findall(r"^\s*\d+ B\s+(\d+) B",text,re.M))
print((m.group(1) if m else "null"),sw)
'
}
while kill -0 14916 2>/dev/null; do
  epoch=$(python3 - <<'PY'
import time
print(time.time_ns()//1000000)
PY
)
  set -- $(sample_pid 14917); cb=$1; cs=$2
  set -- $(sample_pid 14919); wb=$1; ws=$2
  printf '{"kind":"footprint_bytes","epoch_ms":%s,"client_bytes":%s,"client_swapped_bytes":%s,"worker_bytes":%s,"worker_swapped_bytes":%s}\n' "$epoch" "${cb:-null}" "${cs:-0}" "${wb:-null}" "${ws:-0}" >> "$out"
  sleep 60
done
