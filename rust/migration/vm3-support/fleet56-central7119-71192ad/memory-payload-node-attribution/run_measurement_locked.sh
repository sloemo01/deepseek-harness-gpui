#!/bin/bash
# Acquire /tmp/dsh56-runtime-lock without stealing, run one isolated memory measurement, release lock.
set -u
LANE=memory-payload-node-attribution
ART=/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet56-central7119-71192ad/memory-payload-node-attribution
LOCK=/tmp/dsh56-runtime-lock
ISO=/tmp/dsh56-memory-payload-node-attribution-profile
BIN=/Users/devin/dsh-fleet56-runtime/dsh-gpui
echo "$(date -u +%FT%TZ) waiter started pid=$$" >> "$ART/lock-wait.log"
while ! mkdir "$LOCK" 2>/dev/null; do
  sleep 0.001
done
{
  echo "lane=$LANE"
  echo "pid=$$"
  echo "acquired=$(date -u +%FT%TZ)"
} > "$LOCK/owner"
echo "$$" > "$LOCK/pid"
echo "$(date -u +%FT%TZ) lock acquired pid=$$" | tee -a "$ART/lock-wait.log"
cleanup() {
  rc=$?
  echo "$(date -u +%FT%TZ) cleanup begin rc=$rc" >> "$ART/lock-wait.log"
  rm -rf "$ISO"
  rm -rf "$LOCK"
  echo "$(date -u +%FT%TZ) cleanup end" >> "$ART/lock-wait.log"
}
trap cleanup EXIT INT TERM
rm -rf "$ISO"
mkdir -p "$ISO"
echo "$(date -u +%FT%TZ) measurement start" >> "$ART/timestamps.log"
python3 "$ART/measure_memory.py" --shell "$BIN" --artifact "$ART" --isolated "$ISO" --duration 105 --interval 1 > "$ART/measurement-stdout.json" 2> "$ART/measurement-stderr.log"
MRC=$?
echo "$(date -u +%FT%TZ) measurement end rc=$MRC" >> "$ART/timestamps.log"
python3 "$ART/analyze_memory.py" "$ART" > "$ART/analyze-stdout.json" 2> "$ART/analyze-stderr.log" || true
echo "$MRC" > "$ART/measurement-exit-code.txt"
exit "$MRC"
