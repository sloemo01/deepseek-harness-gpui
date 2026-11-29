#!/bin/bash
# Poll the fleet50 manifest at most once per minute, then run the serialized
# memory validation as soon as exact-candidate binaries verify.
ART=/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet50-central2af-2af33fa/memory-base-light
: > "$ART/manifest-poll.jsonl"
echo "$(date -u +%FT%TZ) waiter started pid=$$" > "$ART/wait-and-run.log"
for i in $(seq 1 25); do
  exists=false; valid=false
  test -f /Users/devin/dsh-fleet50-runtime/build-manifest.json && exists=true
  if [ "$exists" = true ]; then
    if python3 "$ART/validate_manifest.py" > "$ART/validate-manifest-poll.stdout.json" 2> "$ART/validate-manifest-poll.stderr.log"; then valid=true; fi
  fi
  printf '{"checked_at":"%s","exists":%s,"valid_exact_candidate":%s}\n' "$(date -u +%Y-%m-%dT%H:%M:%SZ)" "$exists" "$valid" >> "$ART/manifest-poll.jsonl"
  if [ "$valid" = true ]; then
    echo "$(date -u +%FT%TZ) exact candidate manifest valid; starting acquire-and-run" >> "$ART/wait-and-run.log"
    bash "$ART/acquire-and-run.sh" > "$ART/acquire-run.stdout.log" 2> "$ART/acquire-run.stderr.log"
    rc=$?
    echo "$(date -u +%FT%TZ) acquire-and-run finished rc=$rc" >> "$ART/wait-and-run.log"
    exit $rc
  fi
  sleep 60
done
echo "$(date -u +%FT%TZ) manifest wait exhausted" >> "$ART/wait-and-run.log"
exit 75
