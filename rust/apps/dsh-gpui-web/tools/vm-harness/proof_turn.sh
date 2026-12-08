#!/bin/bash
# proof_turn.sh <home> <label>: one deferred-tool turn, retried up to 3 times when
# the GUI startup race leaves the backend unready (no "after" frame).
H=$1; L=$2
for try in 1 2 3 4 5 6; do
  sleep 3
  rm -f /tmp/dsh-probe-lazy-imported /tmp/dsh-probe-lazy-called
  START=$(python3 -c 'import time; print(int(time.time()*1000))')
  ~/dsh-test/lazy_turn.sh $H "Call the probe_lazy_echo tool with text hello42, then reply with exactly what it returned." 45000 --no-build > /dev/null
  if [ -f $H/frames/*after*.png ] 2>/dev/null || ls $H/frames | grep -q after; then break; fi
  echo "[$L] try $try: backend never ready, retrying"
done
echo "[$L] try=$try launch_ms=$START"
echo "[$L] frames: $(ls $H/frames | tr '\n' ' ')"
echo "[$L] imported: $(tr '\n' ' ' < /tmp/dsh-probe-lazy-imported 2>/dev/null)"
echo "[$L] called: $(tr '\n' ' ' < /tmp/dsh-probe-lazy-called 2>/dev/null)"
sed -E 's/\x1b\[[0-9;]*m//g; s/token=[^ &]*/token=REDACTED/g' $H/profile/dsh-native.log \
  | grep -a -E 'activation demanded profile|activation settled|row deferred|activated on first use|promoted to eager|no longer|probe_lazy' | cut -c1-230
cp -R $H/frames /tmp/frames-$L
