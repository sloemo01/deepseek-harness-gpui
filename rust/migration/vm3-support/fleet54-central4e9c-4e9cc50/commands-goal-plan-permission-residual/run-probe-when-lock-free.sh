#!/bin/bash
set -u
ART=/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet54-central4e9c-4e9cc50/commands-goal-plan-permission-residual
LOCK=/tmp/dsh54-runtime-lock
LOG="$ART/logs/runtime-lock.log"
echo "waiter pid $$ started $(date -u +%Y-%m-%dT%H:%M:%SZ)" >> "$LOG"
tries=0
until mkdir "$LOCK" 2>/dev/null; do
  tries=$((tries+1))
  if [ "$tries" -gt 18000 ]; then
    echo "timeout waiting for lock $(date -u +%Y-%m-%dT%H:%M:%SZ)" >> "$LOG"
    exit 2
  fi
  sleep 0.05
done
{
  echo "lane=commands-goal-plan-permission-residual fleet54"
  echo "pid=$$"
  echo "acquired=$(date -u +%Y-%m-%dT%H:%M:%SZ)"
} | tee "$LOCK/owner" >> "$LOG"
echo $$ > "$LOCK/pid"
python3 "$ART/logs/desktop_probe.py" > "$ART/logs/runtime-driver.log" 2> "$ART/logs/runtime-driver.stderr.log"
rc=$?
echo "probe rc=$rc ended=$(date -u +%Y-%m-%dT%H:%M:%SZ)" >> "$LOG"
# Clean only this lane's uniquely identifiable host/process tree before releasing the shared lock.
pkill -f '/tmp/dsh54-gpp-home' 2>/dev/null || true
sleep 1
pkill -9 -f '/tmp/dsh54-gpp-home' 2>/dev/null || true
rm -rf "$LOCK"
echo "released=$(date -u +%Y-%m-%dT%H:%M:%SZ) rc=$rc" >> "$LOG"
exit "$rc"
