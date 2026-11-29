#!/bin/bash
set -u
ART=/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet57-central4265-4265dca/commands-goal-plan-permission-residual
LOCK=/tmp/dsh57-runtime-lock
echo "waiter pid $$ start $(date -u +%Y-%m-%dT%H:%M:%SZ)" >> "$ART/logs/runtime-lock.log"
while ! mkdir "$LOCK" 2>/dev/null; do
  sleep 0.2
done
printf '%s
' 'lane=commands-goal-plan-permission-residual' "pid=$$" "acquired_at=$(date -u +%Y-%m-%dT%H:%M:%SZ)" > "$LOCK/owner"
printf '%s
' "$$" > "$LOCK/pid"
echo "acquired $(date -u +%Y-%m-%dT%H:%M:%SZ) pid $$" >> "$ART/logs/runtime-lock.log"
cleanup() {
  echo "cleanup $(date -u +%Y-%m-%dT%H:%M:%SZ) pid $$" >> "$ART/logs/runtime-lock.log"
  rm -rf "$LOCK"
}
trap cleanup EXIT INT TERM
python3 "$ART/driver/desktop_probe.py" > "$ART/logs/desktop_probe.stdout.log" 2> "$ART/logs/desktop_probe.stderr.log"
rc=$?
echo "$rc" > "$ART/logs/desktop_probe.exitcode"
if [ "$rc" -eq 0 ]; then python3 "$ART/driver/postprocess_runtime.py" >> "$ART/logs/desktop_probe.stdout.log" 2>> "$ART/logs/desktop_probe.stderr.log"; fi
echo "probe_exit=$rc $(date -u +%Y-%m-%dT%H:%M:%SZ)" >> "$ART/logs/runtime-lock.log"
exit "$rc"
