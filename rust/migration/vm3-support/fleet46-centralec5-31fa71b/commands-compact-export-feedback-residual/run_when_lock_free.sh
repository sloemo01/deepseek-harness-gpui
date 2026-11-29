#!/bin/bash
set -u
ART=/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet46-centralec5-31fa71b/commands-compact-export-feedback-residual
LOCK=/tmp/dsh46-runtime-lock
LOG="$ART/lock.log"
echo "wait-start $(date -u +%Y-%m-%dT%H:%M:%SZ) lane=commands-compact-export-feedback-residual pid=$$" >> "$LOG"
deadline=$(( $(date +%s) + 1500 ))
while ! mkdir "$LOCK" 2>/dev/null; do
  if [ "$(date +%s)" -ge "$deadline" ]; then
    echo "lock-timeout $(date -u +%Y-%m-%dT%H:%M:%SZ)" >> "$LOG"
    exit 3
  fi
  sleep 1
done
printf 'lane=commands-compact-export-feedback-residual\npid=%s\nacquired=%s\n' "$$" "$(date -u +%Y-%m-%dT%H:%M:%SZ)" > "$LOCK/owner"
echo "acquired $(date -u +%Y-%m-%dT%H:%M:%SZ) pid=$$" >> "$LOG"
cleanup() {
  rc=$?
  echo "releasing $(date -u +%Y-%m-%dT%H:%M:%SZ) rc=$rc" >> "$LOG"
  rm -f "$LOCK/owner"
  rmdir "$LOCK" 2>/dev/null || true
  exit "$rc"
}
trap cleanup EXIT INT TERM
python3 "$ART/validate_runtime.py" > "$ART/validate_runtime.stdout.log" 2> "$ART/validate_runtime.stderr.log"
rc=$?
echo "runtime-exit $(date -u +%Y-%m-%dT%H:%M:%SZ) rc=$rc" >> "$LOG"
exit "$rc"
