#!/bin/bash
set -u
ART=/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet42-central7ee3-b024858/hero-session-list-visual
LOCK=/tmp/dsh42-runtime-lock
TOKEN="hero-session-list-visual $$ $(date -u +%Y-%m-%dT%H:%M:%SZ) $RANDOM"
mkdir -p "$ART/logs"
echo "wrapper_wait_started_at=$(date -u +%Y-%m-%dT%H:%M:%SZ)" > "$ART/logs/wrapper-runtime.log"
acquired=0
for i in $(seq 1 1800); do
  if mkdir "$LOCK" 2>/dev/null; then acquired=1; printf '%s pid=%s
' "$TOKEN" "$$" > "$LOCK/owner"; echo "lock_acquired_at=$(date -u +%Y-%m-%dT%H:%M:%SZ)" >> "$ART/logs/wrapper-runtime.log"; break; fi
  if [ $((i % 60)) -eq 0 ]; then echo "lock_waiting_${i}=$(date -u +%Y-%m-%dT%H:%M:%SZ) owner=$(cat "$LOCK/owner" 2>/dev/null | head -c 160)" >> "$ART/logs/wrapper-runtime.log"; fi
  sleep 1
done
if [ "$acquired" != 1 ]; then echo "lock_acquire_timeout_at=$(date -u +%Y-%m-%dT%H:%M:%SZ)" >> "$ART/logs/wrapper-runtime.log"; exit 2; fi
cleanup(){
  echo "wrapper_cleanup_started_at=$(date -u +%Y-%m-%dT%H:%M:%SZ)" >> "$ART/logs/wrapper-runtime.log"
  for hp in $(pgrep -f 'dsh42-hslv-seed' 2>/dev/null); do kill "$hp" 2>/dev/null || true; done
  sleep 1
  for hp in $(pgrep -f 'dsh42-hslv-seed' 2>/dev/null); do kill -9 "$hp" 2>/dev/null || true; done
  rm -rf /tmp/dsh42-hslv-seed
  if [ -f "$LOCK/owner" ] && grep -q "pid=$$" "$LOCK/owner" 2>/dev/null; then rm -rf "$LOCK"; echo "lock_released_at=$(date -u +%Y-%m-%dT%H:%M:%SZ)" >> "$ART/logs/wrapper-runtime.log"; fi
}
trap cleanup EXIT
echo "seed_started_at=$(date -u +%Y-%m-%dT%H:%M:%SZ)" >> "$ART/logs/wrapper-runtime.log"
python3 "$ART/seed-host.py" > "$ART/logs/seed-rpc.json" 2> "$ART/logs/seed-error.log"
seed_status=$?
echo "seed_finished_at=$(date -u +%Y-%m-%dT%H:%M:%SZ) status=$seed_status" >> "$ART/logs/wrapper-runtime.log"
if [ "$seed_status" -ne 0 ]; then exit "$seed_status"; fi
bash "$ART/capture-runtime.sh"
cap_status=$?
echo "capture_finished_at=$(date -u +%Y-%m-%dT%H:%M:%SZ) status=$cap_status" >> "$ART/logs/wrapper-runtime.log"
exit "$cap_status"
