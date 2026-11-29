#!/bin/bash
set -u
OUT=/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet48-central5fb-95f4830/right-sidebar-panels-residual
LOCK=/tmp/dsh48-runtime-lock
LOG="$OUT/logs/ui-lock.log"
echo "wait_begin=$(date -u +%Y-%m-%dT%H:%M:%SZ) pid=$$" >> "$LOG"
acquired=0
# Wait fairly for the atomic mkdir lock; never remove or steal another live owner.
for i in $(seq 1 1500); do
  if mkdir "$LOCK" 2>/dev/null; then
    acquired=1
    {
      echo 'lane=right-sidebar-panels-residual'
      echo "pid=$$"
      echo "acquired=$(date -u +%Y-%m-%dT%H:%M:%SZ)"
    } > "$LOCK/owner"
    echo "acquired=$(date -u +%Y-%m-%dT%H:%M:%SZ) pid=$$" >> "$LOG"
    break
  fi
  sleep 1
done
if [ "$acquired" != 1 ]; then
  echo "timeout=$(date -u +%Y-%m-%dT%H:%M:%SZ) pid=$$" >> "$LOG"
  exit 90
fi
python3 "$OUT/driver/right_sidebar_runtime.py" > "$OUT/logs/runtime-driver.stdout.json" 2> "$OUT/logs/runtime-driver.stderr.log"
rc=$?
echo "driver_exit=$rc finished=$(date -u +%Y-%m-%dT%H:%M:%SZ) pid=$$" >> "$LOG"
rm -f "$LOCK/owner"
rmdir "$LOCK" 2>/dev/null || true
echo "released=$(date -u +%Y-%m-%dT%H:%M:%SZ) pid=$$" >> "$LOG"
exit "$rc"
