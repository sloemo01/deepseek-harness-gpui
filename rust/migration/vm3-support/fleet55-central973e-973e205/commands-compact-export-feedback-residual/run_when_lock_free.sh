#!/bin/bash
set -u
ART=/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet55-central973e-973e205/commands-compact-export-feedback-residual
LOCK=/tmp/dsh55-runtime-lock
LANE=commands-compact-export-feedback-residual
echo $$ > "$ART/waiter.pid"
echo "waiter started $(date -u +%Y-%m-%dT%H:%M:%SZ) pid=$$" >> "$ART/runner.nohup.log"
while true; do
  if mkdir "$LOCK" 2>/dev/null; then
    printf 'lane=%s\npid=%s\nacquired=%s\n' "$LANE" "$$" "$(date -u +%Y-%m-%dT%H:%M:%SZ)" > "$LOCK/owner"
    printf '%s\n' "$$" > "$LOCK/pid"
    echo "lock acquired $(date -u +%Y-%m-%dT%H:%M:%SZ) pid=$$" >> "$ART/runner.nohup.log"
    break
  fi
  sleep 0.02
done
cleanup() {
  rc=$?
  echo "runner cleanup $(date -u +%Y-%m-%dT%H:%M:%SZ) rc=$rc pid=$$" >> "$ART/runner.nohup.log"
  if [ -f "$LOCK/pid" ] && [ "$(cat "$LOCK/pid" 2>/dev/null)" = "$$" ]; then
    rm -rf "$LOCK"
    echo "lock released $(date -u +%Y-%m-%dT%H:%M:%SZ) pid=$$" >> "$ART/runner.nohup.log"
  fi
  exit $rc
}
trap cleanup EXIT INT TERM
python3 "$ART/validate_runtime.py" >> "$ART/runner.nohup.log" 2>&1
rc=$?
echo "validator exited $(date -u +%Y-%m-%dT%H:%M:%SZ) rc=$rc" >> "$ART/runner.nohup.log"
exit $rc
