#!/bin/bash
set -u
ART=/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet53-central6839-6839679/commands-goal-plan-permission-residual
end=$((SECONDS+240))
while :; do
  if mkdir /tmp/dsh53-runtime-lock 2>/dev/null; then
    printf 'lane=commands-goal-plan-permission-residual\npid=%s\nacquired_at=%s\npurpose=exact-central-root-rerun\n' "$$" "$(date -u +%Y-%m-%dT%H:%M:%SZ)" > /tmp/dsh53-runtime-lock/owner
    echo "$$" > /tmp/dsh53-runtime-lock/pid
    echo lock_acquired=$(date -u +%Y-%m-%dT%H:%M:%SZ) pid=$$ > "$ART/logs/runtime-driver-centralroot.log"
    break
  fi
  [ $SECONDS -ge $end ] && echo lock_timeout=$(date -u +%Y-%m-%dT%H:%M:%SZ) > "$ART/logs/runtime-driver-centralroot.log" && exit 24
  sleep 0.2
done
echo probe_start=$(date -u +%Y-%m-%dT%H:%M:%SZ) >> "$ART/logs/runtime-driver-centralroot.log"
python3 "$ART/logs/desktop_probe.py" >> "$ART/logs/runtime-driver-centralroot.log" 2> "$ART/logs/runtime-driver-centralroot.stderr.log"
rc=$?
echo probe_end=$(date -u +%Y-%m-%dT%H:%M:%SZ) rc=$rc >> "$ART/logs/runtime-driver-centralroot.log"
cp /tmp/dsh53-desktop-host.stderr "$ART/logs/desktop-host.stderr.log" 2>/dev/null || true
python3 - <<'PY'
import re, pathlib
p=pathlib.Path('/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet53-central6839-6839679/commands-goal-plan-permission-residual/logs/desktop-host.stderr.log')
if p.exists():
    s=p.read_text(errors='replace')
    s=re.sub(r'\?token=[A-Za-z0-9_-]+','?token=<redacted-temp-desktop-token>',s)
    p.write_text(s)
PY
rm -rf /tmp/dsh53-gpp-home /tmp/dsh53-gpp-runtime-workspace /tmp/dsh53-desktop-host.stderr
rm -f /tmp/dsh53-runtime-lock/owner /tmp/dsh53-runtime-lock/pid
rmdir /tmp/dsh53-runtime-lock 2>/dev/null || true
echo lock_released=$(date -u +%Y-%m-%dT%H:%M:%SZ) >> "$ART/logs/runtime-driver-centralroot.log"
exit $rc
