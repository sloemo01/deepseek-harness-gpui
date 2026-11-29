#!/bin/bash
# Serialized runtime-lock acquisition for fleet57 plugin-install-activate-residual.
# Never removes another lane's lock: ownership is established only by atomic mkdir.
set -u
LANE='plugin-install-activate-residual'
LOCK=/tmp/dsh57-runtime-lock
ART='/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet57-central4265-4265dca/plugin-install-activate-residual'
LOG="$ART/runtime-lock-wait.log"
DEADLINE=$(( $(date +%s) + 1200 ))
acquired=0
printf 'wait_start=%s lane=%s pid=%s\n' "$(date -u +%Y-%m-%dT%H:%M:%SZ)" "$LANE" "$$" >> "$LOG"
cleanup() {
  rc=$?
  if [ "$acquired" = 1 ]; then
    printf 'release_at=%s rc=%s\n' "$(date -u +%Y-%m-%dT%H:%M:%SZ)" "$rc" >> "$LOCK/owner.txt" 2>/dev/null || true
    rmdir "$LOCK" 2>/dev/null || true
  fi
}
trap cleanup EXIT
while [ "$(date +%s)" -lt "$DEADLINE" ]; do
  if mkdir "$LOCK" 2>/dev/null; then
    acquired=1
    printf 'lane=%s\npid=%s\nacquired_at=%s\n' "$LANE" "$$" "$(date -u +%Y-%m-%dT%H:%M:%SZ)" > "$LOCK/owner.txt"
    printf 'acquired_at=%s pid=%s\n' "$(date -u +%Y-%m-%dT%H:%M:%SZ)" "$$" >> "$LOG"
    python3 "$ART/run_runtime_validation.py" >> "$ART/runtime-validation-stdout.log" 2>> "$ART/runtime-validation-stderr.log"
    rc=$?
    printf 'validation_exit=%s finished_at=%s\n' "$rc" "$(date -u +%Y-%m-%dT%H:%M:%SZ)" >> "$LOG"
    exit "$rc"
  fi
  owner="$(cat "$LOCK/owner" "$LOCK/owner.txt" 2>/dev/null | tr '\n' ' ' | cut -c1-180)"
  printf 'waiting_at=%s owner=%s\n' "$(date -u +%Y-%m-%dT%H:%M:%SZ)" "$owner" >> "$LOG"
  sleep 0.2
done
printf 'wait_timeout_at=%s\n' "$(date -u +%Y-%m-%dT%H:%M:%SZ)" >> "$LOG"
exit 23
