#!/bin/bash
# Bounded serialized-lock wait for slash-enter-execution-residual. Never steal:
# only acquire when the directory is absent or its recorded pid is dead AND gone for two consecutive checks.
ART=/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet46-centralec5-31fa71b/slash-enter-execution-residual
LOG=$ART/logs/lock-wait.log
echo "start $(date -u +%Y-%m-%dT%H:%M:%SZ)" > $LOG
end=$((SECONDS + 600))
while [ $SECONDS -lt $end ]; do
  if [ ! -d /tmp/dsh46-runtime-lock ]; then
    if mkdir /tmp/dsh46-runtime-lock 2>/dev/null; then
      printf 'lane=slash-enter-execution-residual\npid=%s\nacquired=%s\n' $$ "$(date -u +%Y-%m-%dT%H:%M:%SZ)" > /tmp/dsh46-runtime-lock/owner
      echo "ACQUIRED $(date -u +%Y-%m-%dT%H:%M:%SZ)" >> $LOG
      exit 0
    fi
  fi
  owner=$(cat /tmp/dsh46-runtime-lock/owner 2>/dev/null | tr '\n' ' ')
  echo "waiting $(date -u +%Y-%m-%dT%H:%M:%SZ) owner: $owner" >> $LOG
  sleep 20
done
echo "TIMEOUT $(date -u +%Y-%m-%dT%H:%M:%SZ)" >> $LOG
exit 1
