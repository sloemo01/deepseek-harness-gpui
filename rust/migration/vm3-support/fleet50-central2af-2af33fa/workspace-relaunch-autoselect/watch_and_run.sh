#!/bin/bash
set -u
ART="/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet50-central2af-2af33fa/workspace-relaunch-autoselect"
: > "$ART/logs/manifest-poll.jsonl"
for i in $(seq 1 25); do
  printf '{"checked_at":"%s","exists":%s}\n' "$(date -u +%Y-%m-%dT%H:%M:%SZ)" "$(test -f /Users/devin/dsh-fleet50-runtime/build-manifest.json && echo true || echo false)" >> "$ART/logs/manifest-poll.jsonl"
  if [ -f /Users/devin/dsh-fleet50-runtime/build-manifest.json ]; then
    printf '{"checked_at":"%s","action":"manifest-present-starting-runtime"}\n' "$(date -u +%Y-%m-%dT%H:%M:%SZ)" >> "$ART/logs/manifest-poll.jsonl"
    python3 "$ART/relaunch_runtime.py" > "$ART/logs/driver.stdout.json" 2> "$ART/logs/driver.stderr.log"
    echo $? > "$ART/logs/driver.exit"
    exit 0
  fi
  sleep 60
done
printf '{"checked_at":"%s","action":"manifest-timeout"}\n' "$(date -u +%Y-%m-%dT%H:%M:%SZ)" >> "$ART/logs/manifest-poll.jsonl"
echo 4 > "$ART/logs/driver.exit"
