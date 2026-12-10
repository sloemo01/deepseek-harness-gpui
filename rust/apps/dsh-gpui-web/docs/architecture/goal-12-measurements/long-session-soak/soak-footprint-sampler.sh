#!/bin/sh
out=/Users/devin/soak-results/footprint-samples.jsonl
while kill -0 14916 2>/dev/null; do
  epoch=$(python3 - <<'PY'
import time
print(time.time_ns()//1000000)
PY
)
  client=$(/usr/bin/footprint -p 14917 2>/dev/null | sed -n 's/.*Footprint: \([0-9][0-9]*\) MB.*/\1/p' | head -1)
  worker=$(/usr/bin/footprint -p 14919 2>/dev/null | sed -n 's/.*Footprint: \([0-9][0-9]*\) MB.*/\1/p' | head -1)
  printf '{"kind":"footprint","epoch_ms":%s,"client_mb":%s,"worker_mb":%s}\n' "$epoch" "${client:-null}" "${worker:-null}" >> "$out"
  sleep 60
done
