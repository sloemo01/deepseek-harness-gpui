#!/bin/bash
set -u
ART=/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet52-centralc9ff-c9ff5b7/commands-compact-export-feedback-residual
LOCK=/tmp/dsh52-runtime-lock
LOG="$ART/lock.log"
: > "$LOG"
for i in $(seq 1 15000); do
  if mkdir "$LOCK" 2>/dev/null; then
    printf 'lane=commands-compact-export-feedback-residual\npid=%s\nacquired_at=%s\n' "$$" "$(date -u +%Y-%m-%dT%H:%M:%SZ)" > "$LOCK/owner"
    echo "$(date -u +%Y-%m-%dT%H:%M:%SZ) acquired pid=$$" | tee -a "$LOG"
    python3 "$ART/validate_runtime.py" > "$ART/validate_runtime.stdout.log" 2> "$ART/validate_runtime.stderr.log"
    rc=$?
    echo "$(date -u +%Y-%m-%dT%H:%M:%SZ) validate_exit=$rc" | tee -a "$LOG"
    rm -f "$LOCK/owner"
    rmdir "$LOCK"
    echo "$(date -u +%Y-%m-%dT%H:%M:%SZ) released" | tee -a "$LOG"
    exit "$rc"
  fi
  if [ $((i % 600)) -eq 1 ]; then
    owner=$(cat "$LOCK/owner" 2>/dev/null | tr '\n' ';')
    echo "$(date -u +%Y-%m-%dT%H:%M:%SZ) locked attempt=$i owner=$owner" | tee -a "$LOG"
  fi
  sleep 0.1
done
echo "$(date -u +%Y-%m-%dT%H:%M:%SZ) runtime_blocked_lock_timeout" | tee -a "$LOG"
exit 124
