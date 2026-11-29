#!/bin/bash
set -u
ART=/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet47-centraleb-a70f872/workspace-rows-icons-visual
LOCK=/tmp/dsh47-runtime-lock
TOKEN="lane=workspace-rows-icons-visual pid=$$ acquired=$(date -u +%Y-%m-%dT%H:%M:%SZ) token=$RANDOM"
echo "orchestrator_wait_started_at=$(date -u +%Y-%m-%dT%H:%M:%SZ)" > "$ART/logs/runtime-orchestrator.log"
if ! mkdir "$LOCK" 2>/dev/null; then
  echo "lock_unavailable_at=$(date -u +%Y-%m-%dT%H:%M:%SZ)" >> "$ART/logs/runtime-orchestrator.log"
  cat "$LOCK/owner" 2>/dev/null | sed 's/^/lock_owner=/' >> "$ART/logs/runtime-orchestrator.log"
  exit 2
fi
printf '%s\n' "$TOKEN" > "$LOCK/owner"
echo "lock_acquired_at=$(date -u +%Y-%m-%dT%H:%M:%SZ)" >> "$ART/logs/runtime-orchestrator.log"
cleanup(){
  # capture-runtime normally owns cleanup; this is a fallback for seed/orchestrator failure.
  if [ -f "$LOCK/owner" ] && [ "$(cat "$LOCK/owner" 2>/dev/null)" = "$TOKEN" ]; then
    for hp in $(pgrep -f 'dsh47-wriv-seed' 2>/dev/null); do kill "$hp" 2>/dev/null || true; done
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
HSLV_LOCK_TOKEN="$TOKEN" "$ART/capture-runtime.sh"
STATUS=$?
echo "capture_status=$STATUS" >> "$ART/logs/runtime-orchestrator.log"
exit "$STATUS"
