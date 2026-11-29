#!/bin/sh
ART=/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet55-central973e-973e205/plugin-invoke-registry-residual
LOCK=/tmp/dsh55-runtime-lock
while ! mkdir "$LOCK" 2>/dev/null; do
  sleep 0.05
done
printf 'lane=plugin-invoke-registry-residual\npid=%s\nacquired=%s\ntoken=%s\n' "$$" "$(date -u +%Y-%m-%dT%H:%M:%SZ)" "$$-plugin-invoke-registry" > "$LOCK/owner"
echo "$(date -u +%Y-%m-%dT%H:%M:%SZ) acquired runtime lock pid=$$" >> "$ART/lock.log"
python3 "$ART/driver/validate_runtime.py" > "$ART/validate_runtime.stdout.log" 2> "$ART/validate_runtime.stderr.log"
rc=$?
echo "$(date -u +%Y-%m-%dT%H:%M:%SZ) validation rc=$rc; releasing lock if still owned" >> "$ART/lock.log"
if grep -q "pid=$$" "$LOCK/owner" 2>/dev/null && grep -q "token=$$-plugin-invoke-registry" "$LOCK/owner" 2>/dev/null; then
  rm -f "$LOCK/owner"
  rmdir "$LOCK" 2>/dev/null || true
else
  echo "$(date -u +%Y-%m-%dT%H:%M:%SZ) lock ownership changed externally; not removing current lock" >> "$ART/lock.log"
fi
exit $rc
