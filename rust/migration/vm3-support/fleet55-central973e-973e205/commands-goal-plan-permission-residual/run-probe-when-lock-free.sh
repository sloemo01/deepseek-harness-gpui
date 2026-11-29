#!/bin/bash
set -u
ART=/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet55-central973e-973e205/commands-goal-plan-permission-residual
LOCK=/tmp/dsh55-runtime-lock
echo "waiter pid $$ start $(date -u +%Y-%m-%dT%H:%M:%SZ)" >> "$ART/logs/runtime-lock.log"
while ! mkdir "$LOCK" 2>/dev/null; do
  sleep 0.02
done
printf 'lane=commands-goal-plan-permission-residual\npid=%s\nacquired_at=%s\n' "$$" "$(date -u +%Y-%m-%dT%H:%M:%SZ)" > "$LOCK/owner"
echo "acquired $(date -u +%Y-%m-%dT%H:%M:%SZ) pid $$" >> "$ART/logs/runtime-lock.log"
cleanup() {
  echo "cleanup $(date -u +%Y-%m-%dT%H:%M:%SZ) pid $$" >> "$ART/logs/runtime-lock.log"
  rm -rf "$LOCK"
}
trap cleanup EXIT
python3 "$ART/logs/desktop_probe.py" > "$ART/logs/desktop_probe.stdout.log" 2> "$ART/logs/desktop_probe.stderr.log"
echo $? > "$ART/logs/desktop_probe.exitcode"
