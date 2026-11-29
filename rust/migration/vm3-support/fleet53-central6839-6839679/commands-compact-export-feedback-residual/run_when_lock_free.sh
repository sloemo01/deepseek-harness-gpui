#!/bin/bash
set -u
ART="/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet53-central6839-6839679/commands-compact-export-feedback-residual"
LOCK=/tmp/dsh53-runtime-lock
LOG="$ART/lock.log"
echo "wait_start=$(date -u +%Y-%m-%dT%H:%M:%SZ) pid=$$" > "$LOG"
acquired=0
for i in $(seq 1 1800); do
  if mkdir "$LOCK" 2>/dev/null; then
    printf 'lane=commands-compact-export-feedback-residual\npid=%s\nacquired_at=%s\n' "$$" "$(date -u +%Y-%m-%dT%H:%M:%SZ)" > "$LOCK/owner"
    printf '%s\n' "$$" > "$LOCK/pid"
    acquired=1
    echo "acquired=$(date -u +%Y-%m-%dT%H:%M:%SZ) pid=$$" >> "$LOG"
    break
  fi
  if [ $((i % 60)) -eq 0 ]; then echo "waiting=$(date -u +%Y-%m-%dT%H:%M:%SZ) owner=$(cat "$LOCK/owner" 2>/dev/null | tr '\n' ';')" >> "$LOG"; fi
  sleep 1
done
if [ "$acquired" != 1 ]; then
  echo "not_acquired_timeout=$(date -u +%Y-%m-%dT%H:%M:%SZ)" >> "$LOG"
  exit 3
fi
cleanup() {
  rc=$?
  rm -f "$LOCK/owner" "$LOCK/pid" 2>/dev/null
  rmdir "$LOCK" 2>/dev/null
  echo "released=$(date -u +%Y-%m-%dT%H:%M:%SZ) rc=$rc" >> "$LOG"
  exit $rc
}
trap cleanup EXIT INT TERM
python3 "$ART/validate_runtime.py" > "$ART/validate_runtime.stdout.log" 2> "$ART/validate_runtime.stderr.log"
rc=$?
echo "validate_exit=$rc finished=$(date -u +%Y-%m-%dT%H:%M:%SZ)" >> "$LOG"
exit $rc
