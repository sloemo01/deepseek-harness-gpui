#!/bin/sh
set -eu
ART="/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet54-central4e9c-4e9cc50/commands-compact-export-feedback-residual"
LOCK=/tmp/dsh54-runtime-lock
while ! mkdir "$LOCK" 2>/dev/null; do
  sleep 2
done
printf 'lane=commands-compact-export-feedback-residual
pid=%s
acquired=%s
' "$$" "$(python3 -c 'from datetime import datetime,timezone; print(datetime.now(timezone.utc).isoformat().replace("+00:00","Z"))')" > "$LOCK/owner"
echo "acquired $(cat "$LOCK/owner" | tr '
' ' ')" > "$ART/lock.log"
set +e
python3 "$ART/validate_runtime.py" > "$ART/validate_runtime.stdout.log" 2> "$ART/validate_runtime.stderr.log"
rc=$?
set -e
echo "validate_rc=$rc" >> "$ART/lock.log"
rm -rf "$LOCK"
echo "released=$(python3 -c 'from datetime import datetime,timezone; print(datetime.now(timezone.utc).isoformat().replace("+00:00","Z"))')" >> "$ART/lock.log"
exit $rc
