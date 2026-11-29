#!/bin/sh
ART=/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet50-central2af-2af33fa/commands-catalog-residual
LOCK=/tmp/dsh50-runtime-lock
while ! mkdir "$LOCK" 2>/dev/null; do
  sleep 0.005
done
printf 'lane=commands-catalog-residual
pid=%s
acquired_at=%s
' "$$" "$(date -u +%Y-%m-%dT%H:%M:%SZ)" > "$LOCK/owner"
echo "$(date -u +%Y-%m-%dT%H:%M:%SZ) acquired runtime lock pid=$$" >> "$ART/lock.log"
python3 "$ART/validate_runtime.py" > "$ART/validate_runtime.stdout.log" 2> "$ART/validate_runtime.stderr.log"
rc=$?
echo "$(date -u +%Y-%m-%dT%H:%M:%SZ) validation rc=$rc; releasing lock" >> "$ART/lock.log"
rm -rf "$LOCK"
exit $rc
