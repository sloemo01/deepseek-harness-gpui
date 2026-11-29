#!/bin/bash
# Wait fairly for the shared runtime lock, never removing another owner. When a free instant
# is observed, runtime_probe.py performs the atomic mkdir itself and either launches or exits 3.
set -u
ART="/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet45-central028-94dca89/file-glob-grep-tools-residual"
end=$((SECONDS+900))
while [ $SECONDS -lt $end ]; do
  if [ ! -d /tmp/dsh45-runtime-lock ]; then
    DEEPSEEK_API_KEY="${DEEPSEEK_API_KEY:-}" python3 "$ART/runtime_probe.py" >> "$ART/runtime-watchdog.stdout.log" 2>> "$ART/runtime-watchdog.stderr.log"
    rc=$?
    if [ "$rc" -ne 3 ]; then exit "$rc"; fi
  fi
  sleep 5
done
echo 'watchdog timed out without acquiring runtime lock' >> "$ART/runtime-watchdog.stderr.log"
exit 3
