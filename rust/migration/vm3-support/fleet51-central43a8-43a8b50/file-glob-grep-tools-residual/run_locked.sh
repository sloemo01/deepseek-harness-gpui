#!/bin/bash
set -u
ART=/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet51-central43a8-43a8b50/file-glob-grep-tools-residual
LOCK=/tmp/dsh51-runtime-lock
{
 echo "waiter_pid=$$"
 echo "wait_started=$(date -u +%Y-%m-%dT%H:%M:%SZ)"
} > "$ART/lock-wait.log"
lastlog=0
while ! mkdir "$LOCK" 2>/dev/null; do
  now=$(date +%s)
  if [ "$now" != "$lastlog" ]; then
    printf 'waiting %s owner=' "$(date -u +%Y-%m-%dT%H:%M:%SZ)" >> "$ART/lock-wait.log"
    cat "$LOCK/owner" 2>/dev/null | tr '\n' ';' >> "$ART/lock-wait.log"
    echo >> "$ART/lock-wait.log"
    lastlog=$now
  fi
  sleep 0.05
done
printf 'lane=file-glob-grep-tools-residual\npid=%s\nacquired=%s\n' "$$" "$(date -u +%Y-%m-%dT%H:%M:%SZ)" > "$LOCK/owner"
echo "$$" > "$LOCK/pid"
echo "acquired=$(date -u +%Y-%m-%dT%H:%M:%SZ)" >> "$ART/lock-wait.log"
cleanup() {
  rc=$?
  echo "cleanup_started=$(date -u +%Y-%m-%dT%H:%M:%SZ) rc=$rc" >> "$ART/lock-wait.log"
  rm -f "$LOCK/owner" "$LOCK/pid"
  rmdir "$LOCK" 2>/dev/null
  exit "$rc"
}
trap cleanup EXIT INT TERM
python3 "$ART/drive_desktop_host.py" > "$ART/driver-stdout.txt" 2> "$ART/driver-stderr.txt"
rc=$?
echo "driver_exit=$rc finished=$(date -u +%Y-%m-%dT%H:%M:%SZ)" >> "$ART/lock-wait.log"
exit "$rc"
