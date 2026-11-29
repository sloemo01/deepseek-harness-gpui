#!/bin/bash
set -u
ART="/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet57-central4265-4265dca/terminal-basic-lifecycle-residual"
RUN=/tmp/dsh57-terminal-basic-lifecycle-host
LOCK=/tmp/dsh57-runtime-lock
mkdir -p "$ART/logs"
date -u +%Y-%m-%dT%H:%M:%SZ > "$ART/logs/runtime-script-started-at.txt"
# Wait for the fleet-wide runtime serialization lock; mkdir is the atomic acquire.
# acquire-lock-and-run.py may already hold it for this same lane to avoid shell sleep quantum loss.
if [ "${LOCK_PREACQUIRED:-0}" != "1" ]; then
  while ! mkdir "$LOCK" 2>/dev/null; do
    sleep 0.001
  done
fi
printf 'lane=terminal-basic-lifecycle-residual\npid=%s\nacquired=%s\n' "$$" "$(date -u +%Y-%m-%dT%H:%M:%SZ)" > "$LOCK/owner"
date -u +%Y-%m-%dT%H:%M:%SZ > "$ART/logs/lock-acquired-at.txt"
HOSTPIDS=""
cleanup() {
  status=$?
  for pid in $HOSTPIDS; do kill "$pid" 2>/dev/null || true; done
  if [ -n "${SUP1:-}" ]; then kill "$SUP1" 2>/dev/null || true; fi
  if [ -n "${SUP2:-}" ]; then kill "$SUP2" 2>/dev/null || true; fi
  sleep 1
  for pid in $HOSTPIDS; do kill -9 "$pid" 2>/dev/null || true; done
  if [ -f "$LOCK/owner" ] && grep -q '^lane=terminal-basic-lifecycle-residual' "$LOCK/owner" 2>/dev/null; then
    rm -rf "$LOCK"
    date -u +%Y-%m-%dT%H:%M:%SZ > "$ART/logs/lock-released-at.txt"
  else
    date -u +%Y-%m-%dT%H:%M:%SZ > "$ART/logs/lock-not-owned-at-cleanup.txt"
  fi
  exit "$status"
}
trap cleanup EXIT INT TERM
rm -rf "$RUN"
mkdir -p "$RUN/runtime" "$RUN/project" "$RUN/workspace" "$RUN/home"
rm -f "$ART/runtime-events.jsonl" "$ART/runtime-terminal-e2e.jsonl" "$ART/runtime-lifecycle-probes.jsonl"
date -u +%Y-%m-%dT%H:%M:%SZ > "$ART/logs/host1-launch-requested-at.txt"
python3 "$ART/host_supervisor.py" > "$ART/logs/host-supervisor1.out" 2> "$ART/logs/host-supervisor1.err" &
SUP1=$!
for i in $(seq 1 180); do [ -f "$RUN/ready.json" ] && break; sleep 1; done
if [ ! -f "$RUN/ready.json" ]; then echo 'host1 ready timeout' > "$ART/logs/runtime-error.txt"; exit 2; fi
cp "$RUN/ready.json" "$ART/ready-host1.json"
date -u +%Y-%m-%dT%H:%M:%SZ > "$ART/logs/host1-ready-at.txt"
python3 "$ART/probe_basic.py" > "$ART/logs/probe-basic.out" 2> "$ART/logs/probe-basic.err"
BASIC=$?
echo "$BASIC" > "$ART/logs/probe-basic-exit.txt"
date -u +%Y-%m-%dT%H:%M:%SZ > "$ART/logs/probe-basic-finished-at.txt"
python3 "$ART/probe_attach_abort.py" > "$ART/logs/probe-attach-abort.out" 2> "$ART/logs/probe-attach-abort.err"
ABORT=$?
echo "$ABORT" > "$ART/logs/probe-attach-abort-exit.txt"
date -u +%Y-%m-%dT%H:%M:%SZ > "$ART/logs/probe-attach-abort-finished-at.txt"
python3 "$ART/probe_lifecycle.py" main > "$ART/logs/probe-lifecycle-main.out" 2> "$ART/logs/probe-lifecycle-main.err"
LIFE=$?
echo "$LIFE" > "$ART/logs/probe-lifecycle-main-exit.txt"
date -u +%Y-%m-%dT%H:%M:%SZ > "$ART/logs/probe-lifecycle-main-finished-at.txt"
# probe_lifecycle main terminates Host. Wait for its supervisor before relaunching.
wait "$SUP1" 2>/dev/null
SUP1=""
cp "$ART/runtime-events.jsonl" "$ART/runtime-events-host1.jsonl" 2>/dev/null || true
rm -f "$RUN/ready.json"
date -u +%Y-%m-%dT%H:%M:%SZ > "$ART/logs/host2-launch-requested-at.txt"
python3 "$ART/host_supervisor.py" > "$ART/logs/host-supervisor2.out" 2> "$ART/logs/host-supervisor2.err" &
SUP2=$!
for i in $(seq 1 180); do [ -f "$RUN/ready.json" ] && break; sleep 1; done
if [ ! -f "$RUN/ready.json" ]; then echo 'host2 ready timeout' > "$ART/logs/runtime-error.txt"; exit 3; fi
cp "$RUN/ready.json" "$ART/ready-host2.json"
date -u +%Y-%m-%dT%H:%M:%SZ > "$ART/logs/host2-ready-at.txt"
python3 "$ART/probe_lifecycle.py" postrestart > "$ART/logs/probe-postrestart.out" 2> "$ART/logs/probe-postrestart.err"
POST=$?
echo "$POST" > "$ART/logs/probe-postrestart-exit.txt"
date -u +%Y-%m-%dT%H:%M:%SZ > "$ART/logs/probe-postrestart-finished-at.txt"
HOST2=$(python3 -c 'import json; print(json.load(open("/tmp/dsh57-terminal-basic-lifecycle-host/ready.json"))["pid"])' 2>/dev/null || true)
if [ -n "$HOST2" ]; then kill "$HOST2" 2>/dev/null || true; HOSTPIDS="$HOSTPIDS $HOST2"; fi
wait "$SUP2" 2>/dev/null
SUP2=""
cp "$ART/runtime-events.jsonl" "$ART/runtime-events-host2.jsonl" 2>/dev/null || true
python3 - <<PY > "$ART/runtime-probe-exits.json"
import json
print(json.dumps({"basic": $BASIC, "attach_abort": $ABORT, "lifecycle_main": $LIFE, "postrestart": $POST}, indent=2))
PY
if [ "$BASIC" -eq 0 ] && [ "$ABORT" -eq 0 ] && [ "$LIFE" -eq 0 ] && [ "$POST" -eq 0 ]; then exit 0; fi
exit 10
