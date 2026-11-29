#!/bin/bash
set -u
ART=/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet51-central43a8-43a8b50/commands-compact-export-feedback-residual
LOCK=/tmp/dsh51-runtime-lock
printf 'utc=%s waiter_started pid=%s\n' "$(date -u +%Y-%m-%dT%H:%M:%SZ)" "$$" >> "$ART/lock.log"
acquired=0
cleanup() {
  if [ "$acquired" = 1 ] && [ -f "$LOCK/owner" ] && grep -q "pid=$$" "$LOCK/owner" 2>/dev/null; then
    rm -rf "$LOCK"
    printf 'utc=%s lock=released owner_pid=%s\n' "$(date -u +%Y-%m-%dT%H:%M:%SZ)" "$$" >> "$ART/lock.log"
  fi
}
trap cleanup EXIT INT TERM
# Poll gently. mkdir is atomic; absence of owner means another lane is still initializing, so never remove it.
for i in $(seq 1 24000); do
  if mkdir "$LOCK" 2>/dev/null; then
    acquired=1
    printf 'lane=commands-compact-export-feedback-residual\npid=%s\nacquired=%s\n' "$$" "$(date -u +%Y-%m-%dT%H:%M:%SZ)" > "$LOCK/owner"
    printf 'utc=%s lock=acquired owner_pid=%s\n' "$(date -u +%Y-%m-%dT%H:%M:%SZ)" "$$" >> "$ART/lock.log"
    python3 "$ART/validate_runtime.py" > "$ART/runtime.stdout.log" 2> "$ART/runtime.stderr.log"
    rc=$?
    printf 'utc=%s script_exit=%s\n' "$(date -u +%Y-%m-%dT%H:%M:%SZ)" "$rc" >> "$ART/lock.log"
    exit "$rc"
  fi
  # atomic retry without sleeping; mkdir ownership is still never forced
done
printf 'utc=%s lock=wait_timeout\n' "$(date -u +%Y-%m-%dT%H:%M:%SZ)" >> "$ART/lock.log"
exit 99
