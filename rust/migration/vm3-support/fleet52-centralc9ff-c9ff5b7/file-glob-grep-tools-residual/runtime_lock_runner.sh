#!/bin/bash
set -u
ART="/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet52-centralc9ff-c9ff5b7/file-glob-grep-tools-residual"
end=$(( $(date +%s) + 900 ))
attempt=0
while [ "$(date +%s)" -lt "$end" ]; do
  if [ ! -d /tmp/dsh52-runtime-lock ]; then
    attempt=$((attempt+1))
    echo "$(date -u +%Y-%m-%dT%H:%M:%SZ) attempt=$attempt lock-free-invoking" >> "$ART/runtime-lock-runner.log"
    python3 "$ART/runtime_probe.py" >> "$ART/runtime-probe.stdout.log" 2>> "$ART/runtime-probe.stderr.log"
    rc=$?
    echo "$(date -u +%Y-%m-%dT%H:%M:%SZ) attempt=$attempt exit=$rc" >> "$ART/runtime-lock-runner.log"
    if grep -q 'runtime_lock_acquired' "$ART/runtime-evidence.jsonl" 2>/dev/null; then
      exit "$rc"
    fi
  fi
  sleep 1
done
echo "$(date -u +%Y-%m-%dT%H:%M:%SZ) timeout waiting for runtime lock" >> "$ART/runtime-lock-runner.log"
python3 - <<'PY' >> "$ART/runtime-lock-runner.log"
import json, datetime, os
p='/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet52-centralc9ff-c9ff5b7/file-glob-grep-tools-residual/runtime-summary.json'
if not os.path.exists(p):
    owner={}
    for n in ('owner','pid'):
        try: owner[n]=open('/tmp/dsh52-runtime-lock/'+n).read().strip()
        except Exception: pass
    json.dump({'status':'blocked','blocked_reason':'runtime lock continuously held','lock_owner':owner,'at':datetime.datetime.now(datetime.timezone.utc).isoformat()},open(p,'w'),indent=2)
print('blocked-summary-written')
PY
exit 3
