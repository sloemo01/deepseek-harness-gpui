#!/bin/bash
# Spin for the UI lock, then run validation immediately while holding it.
ART=/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet40-b94d86436/boot-paint-regression
end=$((SECONDS + 1500))
while [ $SECONDS -lt $end ]; do
  if mkdir /tmp/dsh40-ui-lock 2>/dev/null; then
    echo "boot-paint-regression $$ $(date -u +%FT%TZ)" > /tmp/dsh40-ui-lock/owner
    echo "LOCK_ACQUIRED $(date -u +%FT%TZ)"
    LOCK_PREHELD=1 "$ART/run-validation.sh" /Users/devin/dsh-fleet40-runtime/bin/dsh-gpui
    exit $?
  fi
  sleep 2
done
echo "LOCK_NEVER_ACQUIRED"
exit 5
