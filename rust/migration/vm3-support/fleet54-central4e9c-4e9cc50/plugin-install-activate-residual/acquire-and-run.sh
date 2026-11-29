#!/bin/sh
# Atomic serialized runtime owner. Never removes or overrides another lane's lock.
set -eu
ART=/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet54-central4e9c-4e9cc50/plugin-install-activate-residual
LOCK=/tmp/dsh54-runtime-lock
DEADLINE=$(( $(date +%s) + 1500 ))
while ! mkdir "$LOCK" 2>/dev/null; do
  if [ "$(date +%s)" -ge "$DEADLINE" ]; then
    echo 'runtime-lock-acquisition-timeout' > "$ART/runtime-lock-status.txt"
    exit 3
  fi
  sleep 1
done
printf '%s\n' 'lane=plugin-install-activate-residual fleet54' > "$LOCK/owner"
printf '%s\n%s\n' "$$" "$(date -u +%Y-%m-%dT%H:%M:%SZ)" > "$LOCK/pid"
printf '%s\n' "$(date -u +%Y-%m-%dT%H:%M:%SZ)" > "$ART/runtime-lock-acquired.txt"
python3 "$ART/runtime_validate.py"
RC=$?
rm -rf "$LOCK"
printf '%s\n' "$(date -u +%Y-%m-%dT%H:%M:%SZ)" > "$ART/runtime-lock-released.txt"
exit "$RC"
