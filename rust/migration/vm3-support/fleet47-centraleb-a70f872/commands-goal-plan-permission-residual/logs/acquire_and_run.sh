#!/bin/bash
set -u
ART='/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet47-centraleb-a70f872/commands-goal-plan-permission-residual'
LOCK=/tmp/dsh47-runtime-lock
MYPID=$$
acquired=0
release_lock() {
  if [ "$acquired" = 1 ] && grep -q "pid=$MYPID" "$LOCK/owner" 2>/dev/null; then
    rm -rf "$LOCK"
  fi
}
trap release_lock EXIT INT TERM
start=$(date +%s)
while [ $(( $(date +%s) - start )) -lt 1500 ]; do
  if mkdir "$LOCK" 2>/dev/null; then
    acquired=1
    printf 'lane=commands-goal-plan-permission-residual pid=%s acquired=%s\n' "$MYPID" "$(date -u +%Y-%m-%dT%H:%M:%SZ)" > "$LOCK/owner"
    echo "lock_acquired=$(date -u +%Y-%m-%dT%H:%M:%SZ) pid=$MYPID" | tee "$ART/logs/lock-acquisition.log"
    break
  fi
  sleep 0.05
done
if [ "$acquired" != 1 ]; then
  echo "lock_timeout=$(date -u +%Y-%m-%dT%H:%M:%SZ)" | tee "$ART/logs/lock-acquisition.log"
  exit 4
fi
{
  echo "probe_start=$(date -u +%Y-%m-%dT%H:%M:%SZ)"
  python3 "$ART/logs/desktop_probe.py"
  rc=$?
  echo "probe_end=$(date -u +%Y-%m-%dT%H:%M:%SZ) rc=$rc"
} > "$ART/logs/runtime-driver.log" 2> "$ART/logs/runtime-driver.stderr.log"
rc=$(awk -F'rc=' '/probe_end/{print $2}' "$ART/logs/runtime-driver.log" | tail -1)
cp /tmp/dsh47-desktop-host.stderr "$ART/logs/desktop-host.stderr.log" 2>/dev/null || true
python3 "$ART/logs/analyze_probe.py" > "$ART/logs/analyze-probe.stdout.log" 2> "$ART/logs/analyze-probe.stderr.log"
# Cleanup only lane-owned runtime state; never artifact payload caches or other lanes.
rm -rf /tmp/dsh47-gpp-home /tmp/dsh47-gpp-runtime-workspace /tmp/dsh47-desktop-host.stderr /tmp/dsh47-gpp-copy.err
sync 2>/dev/null || true
echo "cleanup_and_release=$(date -u +%Y-%m-%dT%H:%M:%SZ) probe_rc=${rc:-unknown}" >> "$ART/logs/lock-acquisition.log"
exit "${rc:-1}"
