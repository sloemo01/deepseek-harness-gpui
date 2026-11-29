#!/bin/sh
ART=/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet58-central725e-725e33f/plugin-invoke-registry-residual
LOCK=/tmp/dsh58-runtime-lock
START=$(date +%s)
MAXWAIT=480
ATTEMPTS=0
while ! mkdir "$LOCK" 2>/dev/null; do
  ATTEMPTS=$((ATTEMPTS+1))
  NOW=$(date +%s)
  if [ $((NOW-START)) -ge $MAXWAIT ]; then
    printf '{"lane":"plugin-invoke-registry-residual","outcome":"lock_wait_timeout","wait_seconds":%s,"attempts":%s,"at":"%s"}\n' "$((NOW-START))" "$ATTEMPTS" "$(date -u +%Y-%m-%dT%H:%M:%SZ)" > "$ART/runtime-lock-outcome.json"
    exit 23
  fi
  sleep 0.2
done
printf 'lane=plugin-invoke-registry-residual\npid=%s\nacquired_at=%s\ntoken=%s-plugin-invoke-registry\n' "$$" "$(date -u +%Y-%m-%dT%H:%M:%SZ)" "$$" > "$LOCK/owner"
printf '%s\n' "$$" > "$LOCK/pid"
printf '{"lane":"plugin-invoke-registry-residual","outcome":"acquired","pid":%s,"wait_attempts":%s,"acquired_at":"%s"}\n' "$$" "$ATTEMPTS" "$(date -u +%Y-%m-%dT%H:%M:%SZ)" > "$ART/runtime-lock-outcome.json"
echo "$(date -u +%Y-%m-%dT%H:%M:%SZ) acquired runtime lock pid=$$" >> "$ART/lock.log"
python3 "$ART/driver/validate_runtime.py" > "$ART/validate_runtime.stdout.log" 2> "$ART/validate_runtime.stderr.log"
rc=$?
echo "$(date -u +%Y-%m-%dT%H:%M:%SZ) validation rc=$rc; releasing lock if still owned" >> "$ART/lock.log"
if grep -q "pid=$$" "$LOCK/owner" 2>/dev/null && grep -q "token=$$-plugin-invoke-registry" "$LOCK/owner" 2>/dev/null; then
  rm -f "$LOCK/owner" "$LOCK/pid"
  rmdir "$LOCK" 2>/dev/null || true
  printf '{"lane":"plugin-invoke-registry-residual","outcome":"released_after_validation","pid":%s,"validation_rc":%s,"released_at":"%s"}\n' "$$" "$rc" "$(date -u +%Y-%m-%dT%H:%M:%SZ)" > "$ART/runtime-lock-outcome.json"
else
  echo "$(date -u +%Y-%m-%dT%H:%M:%SZ) lock ownership changed externally; not removing current lock" >> "$ART/lock.log"
fi
exit $rc
