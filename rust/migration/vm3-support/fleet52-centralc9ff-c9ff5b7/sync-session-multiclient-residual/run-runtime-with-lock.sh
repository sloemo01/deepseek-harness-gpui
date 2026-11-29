#!/bin/bash
set -u
ART=/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet52-centralc9ff-c9ff5b7/sync-session-multiclient-residual
LOCK=/tmp/dsh52-runtime-lock
start=$(date +%s)
while ! mkdir "$LOCK" 2>/dev/null; do
  now=$(date +%s)
  if [ $((now-start)) -ge 1500 ]; then
    echo "runtime lock busy after 1500s at $(date -u +%Y-%m-%dT%H:%M:%SZ); owner follows" > "$ART/runtime-lock-status.txt"
    cat "$LOCK/owner" 2>/dev/null >> "$ART/runtime-lock-status.txt"
    exit 20
  fi
  sleep 0.05
done
printf "lane=sync-session-multiclient-residual\npid=$$\nacquired=$(date -u +%Y-%m-%dT%H:%M:%SZ)\n" > "$LOCK/owner"
echo "$$" > "$LOCK/pid"
echo "acquired=$(date -u +%Y-%m-%dT%H:%M:%SZ) pid=$$" > "$ART/runtime-lock-status.txt"
python3 "$ART/runtime_validate.py" > "$ART/runtime-driver.stdout" 2> "$ART/runtime-driver.stderr"
code=$?
echo "released=$(date -u +%Y-%m-%dT%H:%M:%SZ) exit=$code" >> "$ART/runtime-lock-status.txt"
rm -rf "$LOCK"
exit $code
