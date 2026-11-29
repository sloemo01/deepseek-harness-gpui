#!/bin/sh
ART=/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet46-centralec5-31fa71b/commands-catalog-residual
LOCK=/tmp/dsh46-runtime-lock
acquired=0
waited=0
while [ "$acquired" -eq 0 ] && [ "$waited" -lt 900 ]; do
  if mkdir "$LOCK" 2>/dev/null; then
    acquired=1
    printf 'lane=commands-catalog-residual\npid=%s\nacquired=%s\n' "$$" "$(date -u +%Y-%m-%dT%H:%M:%SZ)" > "$LOCK/owner"
    printf 'acquired=%s pid=%s\n' "$(date -u +%Y-%m-%dT%H:%M:%SZ)" "$$" >> "$ART/lock.log"
    break
  fi
  sleep 2
  waited=$((waited+2))
done
if [ "$acquired" -eq 0 ]; then
  printf 'failed_to_acquire_after_seconds=%s at=%s\n' "$waited" "$(date -u +%Y-%m-%dT%H:%M:%SZ)" >> "$ART/lock.log"
  exit 97
fi
python3 "$ART/validate_runtime.py" > "$ART/validate_runtime.stdout.log" 2> "$ART/validate_runtime.stderr.log"
rc=$?
printf 'released=%s rc=%s\n' "$(date -u +%Y-%m-%dT%H:%M:%SZ)" "$rc" >> "$ART/lock.log"
rm -f "$LOCK/owner"
rmdir "$LOCK"
exit "$rc"
