#!/bin/bash
set -u
ART="/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet60-centrald6e2-d6e2359/sync-session-multiclient-residual"
LOCK=/tmp/dsh60-runtime-lock
LANE=sync-session-multiclient-residual
{
  echo "wait_started=$(date -u +%Y-%m-%dT%H:%M:%SZ) pid=$$"
} > "$ART/runtime-lock-status.txt"
acquired=0
for i in $(seq 1 300000); do
  if mkdir "$LOCK" 2>/dev/null; then
    acquired=1
    printf 'lane=%s\npid=%s\nacquired_at=%s\n' "$LANE" "$$" "$(date -u +%Y-%m-%dT%H:%M:%SZ)" > "$LOCK/owner"
    echo "acquired=$(date -u +%Y-%m-%dT%H:%M:%SZ) pid=$$" >> "$ART/runtime-lock-status.txt"
    break
  fi
  sleep 0.005
done
if [ "$acquired" != 1 ]; then
  echo "not_acquired_timeout=$(date -u +%Y-%m-%dT%H:%M:%SZ)" >> "$ART/runtime-lock-status.txt"
  echo 'runtime lock not acquired within timeout' > "$ART/runtime-launch-invocation.txt"
  exit 90
fi
echo "python3 $ART/runtime_validate.py" > "$ART/runtime-launch-invocation.txt"
echo "launch_started=$(date -u +%Y-%m-%dT%H:%M:%SZ)" >> "$ART/runtime-launch-invocation.txt"
python3 "$ART/runtime_validate.py" > "$ART/runtime-validate.stdout" 2> "$ART/runtime-validate.stderr"
rc=$?
echo "runtime_validate_exit=$rc finished=$(date -u +%Y-%m-%dT%H:%M:%SZ)" >> "$ART/runtime-launch-invocation.txt"
# Reap direct children still associated with this wrapper; runtime_validate normally
# shuts both hosts down itself. Do not kill unrelated lane processes.
for pid in $(pgrep -P $$ 2>/dev/null); do kill "$pid" 2>/dev/null || true; done
echo "released=$(date -u +%Y-%m-%dT%H:%M:%SZ) pid=$$" >> "$ART/runtime-lock-status.txt"
rm -rf "$LOCK"
exit "$rc"
