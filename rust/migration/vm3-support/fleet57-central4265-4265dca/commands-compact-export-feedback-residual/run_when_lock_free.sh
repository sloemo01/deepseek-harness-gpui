#!/bin/bash
set -u
ART='/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet57-central4265-4265dca/commands-compact-export-feedback-residual'
LOCK='/tmp/dsh57-runtime-lock'
echo "waiter pid $$ started $(date -u +%Y-%m-%dT%H:%M:%SZ)" >> "$ART/lock.log"
while ! mkdir "$LOCK" 2>/dev/null; do sleep 1; done
printf 'lane=commands-compact-export-feedback-residual\npid=%s\nacquired=%s\n' "$$" "$(date -u +%Y-%m-%dT%H:%M:%SZ)" > "$LOCK/owner"
printf '%s\n' "$$" > "$LOCK/pid"
echo "acquired $(date -u +%Y-%m-%dT%H:%M:%SZ) pid $$" >> "$ART/lock.log"
python3 "$ART/validate_runtime.py" > "$ART/validate_runtime.stdout.log" 2> "$ART/validate_runtime.stderr.log"
rc=$?
echo "$rc" > "$ART/validate_runtime.exitcode"
if grep -q 'lane=commands-compact-export-feedback-residual' "$LOCK/owner" 2>/dev/null; then
  rm -f "$LOCK/owner" "$LOCK/pid"
  rmdir "$LOCK" 2>/dev/null
  echo "released $(date -u +%Y-%m-%dT%H:%M:%SZ) rc=$rc" >> "$ART/lock.log"
else
  echo "not releasing foreign/changed lock rc=$rc" >> "$ART/lock.log"
fi
exit "$rc"
