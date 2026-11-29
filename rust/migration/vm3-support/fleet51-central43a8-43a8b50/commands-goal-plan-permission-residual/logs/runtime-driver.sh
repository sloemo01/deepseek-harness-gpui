#!/bin/bash
set -u
ART=/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet51-central43a8-43a8b50/commands-goal-plan-permission-residual
LOCK=/tmp/dsh51-runtime-lock
echo "wait_start=$(date -u +'%Y-%m-%dT%H:%M:%SZ') shellpid=$$"
acquired=0
for i in $(seq 1 900); do
  if mkdir "$LOCK" 2>/dev/null; then
    acquired=1
    printf 'lane=commands-goal-plan-permission-residual\npid=%s\nacquired_at=%s\n' "$$" "$(date -u +'%Y-%m-%dT%H:%M:%SZ')" > "$LOCK/owner"
    echo "lock_acquired=$(date -u +'%Y-%m-%dT%H:%M:%SZ') pid=$$"
    break
  fi
  sleep 1
done
if [ "$acquired" != 1 ]; then
  echo "lock_timeout=$(date -u +'%Y-%m-%dT%H:%M:%SZ')"
  exit 24
fi
cleanup() {
  rc=$?
  echo "cleanup_start=$(date -u +'%Y-%m-%dT%H:%M:%SZ') rc=$rc"
  pkill -TERM -P $$ 2>/dev/null || true
  # The probe normally stops its desktop-host child. Ensure only lane-owned process paths are matched.
  pkill -f '/Users/devin/dsh-fleet51-runtime/dsh desktop-host /Users/devin/dsh41-integrated-build /tmp/dsh51-gpp-home' 2>/dev/null || true
  if [ -f "$LOCK/owner" ] && grep -q 'lane=commands-goal-plan-permission-residual' "$LOCK/owner"; then
    rm -f "$LOCK/owner"
    rmdir "$LOCK" 2>/dev/null || true
    echo "lock_released=$(date -u +'%Y-%m-%dT%H:%M:%SZ')"
  else
    echo "lock_not_removed_foreign_or_already_replaced=$(date -u +'%Y-%m-%dT%H:%M:%SZ')"
  fi
  rm -rf /tmp/dsh51-gpp-home /tmp/dsh51-gpp-runtime-workspace /tmp/dsh51-desktop-host.stderr
  echo "cleanup_done=$(date -u +'%Y-%m-%dT%H:%M:%SZ')"
  exit "$rc"
}
trap cleanup EXIT
echo "probe_start=$(date -u +'%Y-%m-%dT%H:%M:%SZ')"
python3 "$ART/logs/desktop_probe.py"
rc=$?
echo "probe_end=$(date -u +'%Y-%m-%dT%H:%M:%SZ') rc=$rc"
exit "$rc"
