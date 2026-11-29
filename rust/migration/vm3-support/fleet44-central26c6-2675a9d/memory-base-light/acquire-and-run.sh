#!/bin/bash
# Atomic serialized lock acquisition for fleet44 memory-base-light.  This
# script never removes another lane's lock: it only uses mkdir when absent.
ART=/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet44-central26c6-2675a9d/memory-base-light
LOCK=/tmp/dsh44-runtime-lock
: > "$ART/lock-wait.log"
while true; do
  if mkdir "$LOCK" 2>/dev/null; then
    printf 'lane=memory-base-light\npid=%s\nacquired=%s\n' "$$" "$(date -u +%FT%TZ)" > "$LOCK/owner"
    printf '%s\n' "$$" > "$LOCK/pid"
    sleep 0.4
    if [ -d "$LOCK" ] && grep -q 'lane=memory-base-light' "$LOCK/owner" 2>/dev/null; then
      echo "$(date -u +%FT%TZ) lock acquired pid=$$" | tee -a "$ART/lock-wait.log" "$ART/timestamps.log"
      break
    fi
    echo "$(date -u +%FT%TZ) lock vanished during ownership verification; retrying" | tee -a "$ART/lock-wait.log"
  fi
  sleep 0.01
done

cd /Users/devin/dsh41-integrated-build || exit 97
bash "$ART/run-validation.sh"
RUN_RC=$?

# Release only our own lock after the gate has terminated its process tree.
if [ -d "$LOCK" ] && grep -q 'lane=memory-base-light' "$LOCK/owner" 2>/dev/null; then
  rm -f "$LOCK/owner" "$LOCK/pid"
  rmdir "$LOCK" 2>/dev/null
  echo "$(date -u +%FT%TZ) lock released rc=$RUN_RC" | tee -a "$ART/lock-wait.log" "$ART/timestamps.log"
else
  echo "$(date -u +%FT%TZ) lock was not ours at release time; left untouched rc=$RUN_RC" | tee -a "$ART/lock-wait.log" "$ART/timestamps.log"
fi
exit "$RUN_RC"
