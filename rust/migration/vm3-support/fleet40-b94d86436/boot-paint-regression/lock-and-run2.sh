#!/bin/bash
ART=/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet40-b94d86436/boot-paint-regression
end=$((SECONDS + 1500))
while [ $SECONDS -lt $end ]; do
  if mkdir /tmp/dsh40-ui-lock 2>/dev/null; then
    echo "boot-paint-regression-r2 $$ $(date -u +%FT%TZ)" > /tmp/dsh40-ui-lock/owner
    echo "LOCK_ACQUIRED $(date -u +%FT%TZ)"
    # stale instance socket from round 1 would forward; clear instance dir only
    rm -rf /tmp/dsh40-boot-paint-profile/instance
    "$ART/run-validation2.sh" /Users/devin/dsh-fleet40-runtime/bin/dsh-gpui
    rc=$?
    rm -f /tmp/dsh40-ui-lock/owner
    rmdir /tmp/dsh40-ui-lock 2>/dev/null
    echo "$(date -u +%FT%TZ) round2 lock released" >> "$ART/timestamps.log"
    echo "ROUND2_EXIT=$rc"
    exit $rc
  fi
  sleep 2
done
echo "LOCK_NEVER_ACQUIRED"
exit 5
