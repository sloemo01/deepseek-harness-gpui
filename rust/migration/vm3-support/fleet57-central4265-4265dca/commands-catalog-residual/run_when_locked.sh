#!/bin/sh
ART=/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet57-central4265-4265dca/commands-catalog-residual
LOCK=/tmp/dsh57-runtime-lock
while ! mkdir "$LOCK" 2>/dev/null; do
  sleep 0.01
done
printf 'lane=commands-catalog-residual\npid=%s\nacquired=%s\ntoken=%s\n' "$$" "$(date -u +%Y-%m-%dT%H:%M:%SZ)" "$$-commands-catalog" > "$LOCK/owner"
echo "$(date -u +%Y-%m-%dT%H:%M:%SZ) acquired runtime lock pid=$$" >> "$ART/lock.log"
python3 "$ART/validate_runtime.py" > "$ART/validate_runtime.stdout.log" 2> "$ART/validate_runtime.stderr.log"
rc=$?
echo "$(date -u +%Y-%m-%dT%H:%M:%SZ) validation rc=$rc; releasing lock if still owned" >> "$ART/lock.log"
if grep -q "pid=$$" "$LOCK/owner" 2>/dev/null && grep -q "token=$$-commands-catalog" "$LOCK/owner" 2>/dev/null; then
  rm -f "$LOCK/owner" "$LOCK/pid" 2>/dev/null
  rmdir "$LOCK" 2>/dev/null || true
else
  echo "$(date -u +%Y-%m-%dT%H:%M:%SZ) lock ownership changed externally; not removing current lock" >> "$ART/lock.log"
fi
exit $rc
