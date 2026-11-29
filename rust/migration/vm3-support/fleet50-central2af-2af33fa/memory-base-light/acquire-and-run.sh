#!/bin/bash
# Atomic serialized lock acquisition for fleet50 memory-base-light.  This
# script never removes another lane's lock: it only uses mkdir when absent.
ART=/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet50-central2af-2af33fa/memory-base-light
LOCK=/tmp/dsh50-runtime-lock
: > "$ART/lock-wait.log"
python3 "$ART/validate_manifest.py" > "$ART/validate-manifest.stdout.json" 2> "$ART/validate-manifest.stderr.log"
VERIFY_RC=$?
if [ "$VERIFY_RC" -ne 0 ]; then
  echo "$(date -u +%FT%TZ) manifest verification failed rc=$VERIFY_RC" | tee -a "$ART/lock-wait.log" "$ART/timestamps.log"
  exit "$VERIFY_RC"
fi
{
  echo -n 'verified_head='
  git -C /Users/devin/dsh-central-baea rev-parse HEAD
  echo 'status_short'
  git -C /Users/devin/dsh-central-baea status --short
} > "$ART/runtime-worktree-verification.txt" 2>&1
if ! grep -q '^verified_head=2af33fae601a4cfcadca2582fa313f4737286564$' "$ART/runtime-worktree-verification.txt"; then
  echo "$(date -u +%FT%TZ) runtime source worktree head mismatch" | tee -a "$ART/lock-wait.log" "$ART/timestamps.log"
  exit 98
fi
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

# Re-verify immediately before launch after any lock wait.
python3 "$ART/validate_manifest.py" > "$ART/validate-manifest-final.stdout.json" 2> "$ART/validate-manifest-final.stderr.log"
VERIFY_RC=$?
if [ "$VERIFY_RC" -ne 0 ]; then
  echo "$(date -u +%FT%TZ) pre-launch manifest verification failed rc=$VERIFY_RC" | tee -a "$ART/lock-wait.log" "$ART/timestamps.log"
  if [ -d "$LOCK" ] && grep -q 'lane=memory-base-light' "$LOCK/owner" 2>/dev/null; then rm -f "$LOCK/owner" "$LOCK/pid"; rmdir "$LOCK" 2>/dev/null; fi
  exit "$VERIFY_RC"
fi

cd /Users/devin/dsh-central-baea || exit 97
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
