#!/bin/bash
set -u
ART="/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet52-centralc9ff-c9ff5b7/commands-goal-plan-permission-residual"
LOCK=/tmp/dsh52-runtime-lock
LANE=commands-goal-plan-permission-residual
echo "wait_started_at=$(date -u +%Y-%m-%dT%H:%M:%SZ) pid=$$" >> "$ART/logs/lock-acquisition.log"
while ! mkdir "$LOCK" 2>/dev/null; do
  sleep 0.05
done
printf 'lane=%s\npid=%s\nacquired_at=%s\n' "$LANE" "$$" "$(date -u +%Y-%m-%dT%H:%M:%SZ)" > "$LOCK/owner"
echo "acquired_at=$(date -u +%Y-%m-%dT%H:%M:%SZ) pid=$$" >> "$ART/logs/lock-acquisition.log"
cleanup() {
  echo "released_at=$(date -u +%Y-%m-%dT%H:%M:%SZ) pid=$$" >> "$ART/logs/lock-acquisition.log"
  rm -rf /tmp/dsh52-gpp-home /tmp/dsh52-gpp-runtime-workspace /tmp/dsh52-gpp-runtime-install
  rm -f /tmp/dsh52-gpp-desktop-host.stderr
  if [ -f "$LOCK/owner" ] && grep -q "pid=$$" "$LOCK/owner" 2>/dev/null; then
    rm -f "$LOCK/owner"
    rmdir "$LOCK" 2>/dev/null || true
  fi
}
trap cleanup EXIT
rm -rf /tmp/dsh52-gpp-home /tmp/dsh52-gpp-runtime-workspace /tmp/dsh52-gpp-runtime-install
rm -f /tmp/dsh52-gpp-desktop-host.stderr
python3 "$ART/logs/desktop_probe.py" > "$ART/logs/runtime-driver.log" 2> "$ART/logs/runtime-driver.stderr.log"
probe_status=$?
echo "probe_status=$probe_status probe_finished_at=$(date -u +%Y-%m-%dT%H:%M:%SZ)" >> "$ART/logs/lock-acquisition.log"
cp /tmp/dsh52-gpp-desktop-host.stderr "$ART/logs/desktop-host.stderr.log" 2>/dev/null || true
if [ -f "$ART/runtime-probe.json" ]; then
  python3 "$ART/logs/analyze_probe.py" > "$ART/logs/analyze-probe.stdout.log" 2> "$ART/logs/analyze-probe.stderr.log"
  echo "analyze_status=$?" >> "$ART/logs/lock-acquisition.log"
fi
exit "$probe_status"
