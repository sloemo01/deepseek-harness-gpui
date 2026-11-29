#!/bin/bash
ART='/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet50-central2af-2af33fa/choose-workspace-picker'
MANIFEST='/Users/devin/dsh-fleet50-runtime/build-manifest.json'
: > "$ART/manifest-poll.log"
for i in $(seq 1 25); do
  printf '%s poll=%s exists=' "$(date -u +%Y-%m-%dT%H:%M:%SZ)" "$i" >> "$ART/manifest-poll.log"
  if test -f "$MANIFEST"; then
    echo yes >> "$ART/manifest-poll.log"
    exit 0
  fi
  echo no >> "$ART/manifest-poll.log"
  sleep 60
done
exit 2
