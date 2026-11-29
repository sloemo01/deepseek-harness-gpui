#!/bin/bash
# Atomic lock-acquire + validation runner for memory-base-light.
ART=/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet40-b94d86436/memory-base-light
LOCK=/tmp/dsh40-ui-lock
while true; do
  if mkdir "$LOCK" 2>/dev/null; then
    echo "memory-base-light $$ $(date -u +%FT%TZ)" > "$LOCK/owner"
    # verify ownership survived (another lane's late rmdir can delete a freshly acquired lock)
    sleep 0.5
    if [ -d "$LOCK" ] && grep -q memory-base-light "$LOCK/owner" 2>/dev/null; then
      echo "$(date -u +%FT%TZ) lock acquired and verified" >> "$ART/timestamps.log"
      break
    fi
    echo "$(date -u +%FT%TZ) lock stolen/deleted during verification; retrying" >> "$ART/timestamps.log"
  fi
  sleep 0.3
done

# run validation (script itself must not touch the lock)
bash "$ART/run-validation.sh"
RUN_RC=$?

# release lock only if still ours
if grep -q memory-base-light "$LOCK/owner" 2>/dev/null; then
  rm -f "$LOCK/owner"
  rmdir "$LOCK" 2>/dev/null
  echo "$(date -u +%FT%TZ) lock released" >> "$ART/timestamps.log"
else
  echo "$(date -u +%FT%TZ) lock no longer ours at release time; left as-is" >> "$ART/timestamps.log"
fi
echo "run rc=$RUN_RC"
