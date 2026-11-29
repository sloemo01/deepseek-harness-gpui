#!/bin/bash
# fleet52 adaptation: same measurement method, exact c9ff binary and dsh52 lock.
# Acquire /tmp/dsh52-runtime-lock without stealing, run one isolated memory measurement, release lock.
set -u
LANE=memory-payload-node-attribution
ART=/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet52-centralc9ff-c9ff5b7/memory-payload-node-attribution
LOCK=/tmp/dsh52-runtime-lock
ISO=/tmp/dsh52-memory-payload-node-attribution-profile
BIN=/tmp/dshcentralrel-target/release/dsh-gpui
echo "$(date -u +%FT%TZ) waiter started pid=$$" >> "$ART/lock-wait.log"
while ! mkdir "$LOCK" 2>/dev/null; do
  sleep 0.03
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
