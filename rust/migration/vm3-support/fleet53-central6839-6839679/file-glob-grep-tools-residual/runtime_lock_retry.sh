#!/bin/sh
# Fair serialized-runtime retry: inspect no more than once per minute; never remove/steal a lock.
ART=/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet53-central6839-6839679/file-glob-grep-tools-residual
for attempt in 2 3 4 5 6; do
  sleep 60
  echo "$(date -u +%Y-%m-%dT%H:%M:%SZ) attempt=$attempt inspecting" >> "$ART/runtime-lock-retry.log"
  if [ ! -d /tmp/dsh53-runtime-lock ]; then
    echo "$(date -u +%Y-%m-%dT%H:%M:%SZ) attempt=$attempt lock appears free; launching probe" >> "$ART/runtime-lock-retry.log"
    python3 "$ART/runtime_probe.py" > "$ART/runtime-probe-retry.stdout.log" 2> "$ART/runtime-probe-retry.stderr.log"
    echo "$(date -u +%Y-%m-%dT%H:%M:%SZ) attempt=$attempt probe_exit=$?" >> "$ART/runtime-lock-retry.log"
    exit 0
  fi
  owner=$(cat /tmp/dsh53-runtime-lock/owner 2>/dev/null | tr '\n' ' ')
  echo "$(date -u +%Y-%m-%dT%H:%M:%SZ) attempt=$attempt held owner=$owner" >> "$ART/runtime-lock-retry.log"
done
exit 4
