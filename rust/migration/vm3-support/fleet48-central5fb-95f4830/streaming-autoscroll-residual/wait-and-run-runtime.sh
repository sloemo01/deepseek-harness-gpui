#!/bin/sh
set -u
OUT=/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet48-central5fb-95f4830/streaming-autoscroll-residual
LOCK=/tmp/dsh48-runtime-lock
LOG=$OUT/runtime-wrapper.log
: > "$LOG"
end=$(( $(date +%s) + 720 ))
echo "$(date -u +%Y-%m-%dT%H:%M:%SZ) wrapper start pid=$$" >> "$LOG"
while [ "$(date +%s)" -lt "$end" ]; do
  if [ -d "$LOCK" ]; then
    owner=$(cat "$LOCK/owner" 2>/dev/null | tr '\n' ' ' || true)
    echo "$(date -u +%Y-%m-%dT%H:%M:%SZ) lock busy $owner" >> "$LOG"
    sleep 8
    continue
  fi
  echo "$(date -u +%Y-%m-%dT%H:%M:%SZ) lock appears free; attempting atomic acquire via runtime script" >> "$LOG"
  python3 "$OUT/run-runtime.py" >> "$LOG" 2>&1
  rc=$?
  echo "$(date -u +%Y-%m-%dT%H:%M:%SZ) runtime script exit=$rc" >> "$LOG"
  exit "$rc"
done
echo "$(date -u +%Y-%m-%dT%H:%M:%SZ) wrapper timeout" >> "$LOG"
exit 4
