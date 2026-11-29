#!/bin/bash
ART=/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet53-central6839-6839679/upload-gates-retry-residual
end=$((SECONDS+900))
while [ $SECONDS -lt $end ]; do
  if [ ! -d /tmp/dsh53-runtime-lock ]; then
    echo "$(date -u +%Y-%m-%dT%H:%M:%SZ) lock appears free; attempting atomic mkdir" >> "$ART/lock-wait.log"
    python3 "$ART/driver/runtime_smoke.py" >> "$ART/logs/runtime-wrapper.stdout.log" 2>> "$ART/logs/runtime-wrapper.stderr.log"
    echo $? > "$ART/runtime-wrapper.exitcode"
    exit 0
  fi
  owner=$(tr '\n' ' ' < /tmp/dsh53-runtime-lock/owner 2>/dev/null)
  echo "$(date -u +%Y-%m-%dT%H:%M:%SZ) locked: $owner" >> "$ART/lock-wait.log"
  sleep 2
done
echo "$(date -u +%Y-%m-%dT%H:%M:%SZ) timed out waiting for lock" >> "$ART/lock-wait.log"
echo 75 > "$ART/runtime-wrapper.exitcode"
