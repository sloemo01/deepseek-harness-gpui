#!/bin/bash
set -u
ART=/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet56-central7119-71192ad/commands-goal-plan-permission-residual
LOCK=/tmp/dsh56-runtime-lock
echo "waiter pid $$ start $(date -u +%Y-%m-%dT%H:%M:%SZ)" >> "$ART/logs/runtime-lock.log"
while ! mkdir "$LOCK" 2>/dev/null; do
  sleep 0.2
done
printf '%s\n' 'lane=commands-goal-plan-permission-residual' "pid=$$" "acquired_at=$(date -u +%Y-%m-%dT%H:%M:%SZ)" > "$LOCK/owner"
echo "acquired $(date -u +%Y-%m-%dT%H:%M:%SZ) pid $$" >> "$ART/logs/runtime-lock.log"
cleanup() {
  echo "cleanup $(date -u +%Y-%m-%dT%H:%M:%SZ) pid $$" >> "$ART/logs/runtime-lock.log"
  rm -rf "$LOCK"
}
trap cleanup EXIT INT TERM
python3 "$ART/driver/desktop_probe.py" > "$ART/logs/desktop_probe.stdout.log" 2> "$ART/logs/desktop_probe.stderr.log"
rc=$?
echo "$rc" > "$ART/logs/desktop_probe.exitcode"
echo "probe_exit=$rc $(date -u +%Y-%m-%dT%H:%M:%SZ)" >> "$ART/logs/runtime-lock.log"
exit "$rc"
