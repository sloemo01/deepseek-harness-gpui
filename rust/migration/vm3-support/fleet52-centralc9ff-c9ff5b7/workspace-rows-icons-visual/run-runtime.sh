#!/bin/bash
set -u
ART=/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet52-centralc9ff-c9ff5b7/workspace-rows-icons-visual
LOCK=/tmp/dsh52-runtime-lock
TOKEN_SUFFIX=$RANDOM
echo "orchestrator_wait_started_at=$(date -u +%Y-%m-%dT%H:%M:%SZ)" > "$ART/logs/runtime-orchestrator.log"
ACQUIRED=0
for attempt in $(seq 1 600); do
  if mkdir "$LOCK" 2>/dev/null; then
    ACQUIRED=1
    break
  fi
  if [ $((attempt % 15)) -eq 1 ]; then
    echo "lock_unavailable_at=$(date -u +%Y-%m-%dT%H:%M:%SZ) attempt=$attempt" >> "$ART/logs/runtime-orchestrator.log"
    cat "$LOCK/owner" 2>/dev/null | sed 's/^/lock_owner=/' >> "$ART/logs/runtime-orchestrator.log"
  fi
  sleep 2
done
if [ "$ACQUIRED" != 1 ]; then
  echo "lock_acquisition_timeout_at=$(date -u +%Y-%m-%dT%H:%M:%SZ)" >> "$ART/logs/runtime-orchestrator.log"
  exit 2
fi
TOKEN="lane=workspace-rows-icons-visual pid=$$ acquired=$(date -u +%Y-%m-%dT%H:%M:%SZ) token=$TOKEN_SUFFIX"
printf '%s\n' "$TOKEN" > "$LOCK/owner"
echo "lock_acquired_at=$(date -u +%Y-%m-%dT%H:%M:%SZ)" >> "$ART/logs/runtime-orchestrator.log"
cleanup(){
  # capture-runtime normally owns cleanup; this is a fallback for seed/orchestrator failure.
  if [ -f "$LOCK/owner" ] && [ "$(cat "$LOCK/owner" 2>/dev/null)" = "$TOKEN" ]; then
    for hp in $(pgrep -f 'dsh52-wriv-seed' 2>/dev/null); do kill "$hp" 2>/dev/null || true; done
    rm -rf "$LOCK"
    echo "fallback_lock_released_at=$(date -u +%Y-%m-%dT%H:%M:%SZ)" >> "$ART/logs/runtime-orchestrator.log"
  fi
}
trap cleanup EXIT
echo "seed_started_at=$(date -u +%Y-%m-%dT%H:%M:%SZ)" >> "$ART/logs/runtime-orchestrator.log"
python3 "$ART/seed-host.py" > "$ART/logs/seed-rpc.json" 2> "$ART/logs/seed-error.log"
SEED_STATUS=$?
echo "seed_status=$SEED_STATUS" >> "$ART/logs/runtime-orchestrator.log"
echo "seed_finished_at=$(date -u +%Y-%m-%dT%H:%M:%SZ)" >> "$ART/logs/runtime-orchestrator.log"
if [ "$SEED_STATUS" != 0 ]; then exit "$SEED_STATUS"; fi
WRIV_LOCK_TOKEN="$TOKEN" "$ART/capture-runtime.sh"
STATUS=$?
echo "capture_status=$STATUS" >> "$ART/logs/runtime-orchestrator.log"
exit "$STATUS"
