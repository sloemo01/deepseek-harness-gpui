#!/bin/bash
set -u
ART="/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet54-central4e9c-4e9cc50/terminal-basic-lifecycle-residual"
RUN=/tmp/dsh54-terminal-basic-lifecycle-host
RUNNER=$(cat "$ART/logs/runner.pid")
# The lane already owns /tmp/dsh54-runtime-lock through this runner. Freeze the
# deadlocked first attempt, clean only its child tree, and reuse the same owned
# serialization epoch for the corrected production-shaped runtime root.
kill -STOP "$RUNNER" 2>/dev/null || true
for pid in $(pgrep -f 'dsh54-terminal-basic-lifecycle-host|host_supervisor.py' 2>/dev/null); do
  [ "$pid" = "$$" ] && continue
  kill "$pid" 2>/dev/null || true
done
sleep 1
for pid in $(pgrep -f 'dsh54-terminal-basic-lifecycle-host|host_supervisor.py' 2>/dev/null); do
  [ "$pid" = "$$" ] && continue
  kill -9 "$pid" 2>/dev/null || true
done
mkdir -p "$ART/logs/invalid-empty-runtime-first-attempt"
for f in "$ART"/runtime-events.jsonl "$ART"/runtime-terminal-e2e.jsonl "$ART"/runtime-lifecycle-probes.jsonl "$ART"/runtime-attach-abort.jsonl "$ART"/logs/probe-basic.out "$ART"/logs/probe-basic.err "$ART"/logs/probe-attach-abort.out "$ART"/logs/probe-attach-abort.err "$ART"/logs/probe-lifecycle-main.out "$ART"/logs/probe-lifecycle-main.err "$RUN/host-stderr.log" "$RUN/host-stdout.log"; do
  [ -e "$f" ] && cp "$f" "$ART/logs/invalid-empty-runtime-first-attempt/$(basename "$f")" 2>/dev/null || true
done
printf '%s\n' 'first attempt used empty synthetic runtime root; session/create failed before terminal probes because central 4e9cc501 requires product-plugin resolution. Harness setup corrected to exact read-only runtime source root plus symlinked payload; see host_supervisor.py.' > "$ART/logs/invalid-empty-runtime-first-attempt/README.txt"
rm -rf "$RUN"
mkdir -p "$RUN/project" "$RUN/workspace" "$RUN/home"
rm -f "$ART/runtime-events.jsonl" "$ART/runtime-terminal-e2e.jsonl" "$ART/runtime-lifecycle-probes.jsonl" "$ART/runtime-attach-abort.jsonl"
date -u +%Y-%m-%dT%H:%M:%SZ > "$ART/logs/corrected-host1-launch-requested-at.txt"
python3 "$ART/host_supervisor.py" > "$ART/logs/host-supervisor1.out" 2> "$ART/logs/host-supervisor1.err" &
SUP1=$!
for i in $(seq 1 180); do [ -f "$RUN/ready.json" ] && break; sleep 1; done
if [ ! -f "$RUN/ready.json" ]; then echo 'corrected host1 ready timeout' > "$ART/logs/runtime-error.txt"; exit 2; fi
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
wait "$SUP1" 2>/dev/null
cp "$ART/runtime-events.jsonl" "$ART/runtime-events-host1.jsonl" 2>/dev/null || true
rm -f "$RUN/ready.json"
date -u +%Y-%m-%dT%H:%M:%SZ > "$ART/logs/host2-launch-requested-at.txt"
python3 "$ART/host_supervisor.py" > "$ART/logs/host-supervisor2.out" 2> "$ART/logs/host-supervisor2.err" &
SUP2=$!
for i in $(seq 1 180); do [ -f "$RUN/ready.json" ] && break; sleep 1; done
if [ ! -f "$RUN/ready.json" ]; then echo 'corrected host2 ready timeout' > "$ART/logs/runtime-error.txt"; exit 3; fi
cp "$RUN/ready.json" "$ART/ready-host2.json"
date -u +%Y-%m-%dT%H:%M:%SZ > "$ART/logs/host2-ready-at.txt"
python3 "$ART/probe_lifecycle.py" postrestart > "$ART/logs/probe-postrestart.out" 2> "$ART/logs/probe-postrestart.err"
POST=$?
echo "$POST" > "$ART/logs/probe-postrestart-exit.txt"
date -u +%Y-%m-%dT%H:%M:%SZ > "$ART/logs/probe-postrestart-finished-at.txt"
HOST2=$(python3 -c 'import json; print(json.load(open("/tmp/dsh54-terminal-basic-lifecycle-host/ready.json"))["pid"])' 2>/dev/null || true)
if [ -n "$HOST2" ]; then kill "$HOST2" 2>/dev/null || true; fi
wait "$SUP2" 2>/dev/null
cp "$ART/runtime-events.jsonl" "$ART/runtime-events-host2.jsonl" 2>/dev/null || true
python3 - <<PY > "$ART/runtime-probe-exits.json"
import json
print(json.dumps({"basic": $BASIC, "attach_abort": $ABORT, "lifecycle_main": $LIFE, "postrestart": $POST}, indent=2))
PY
# Let the original lock-owning runner receive its termination trap and release
# the lock exactly once, after the corrected process tree has exited.
kill -TERM "$RUNNER" 2>/dev/null || true
kill -CONT "$RUNNER" 2>/dev/null || true
if [ "$BASIC" -eq 0 ] && [ "$ABORT" -eq 0 ] && [ "$LIFE" -eq 0 ] && [ "$POST" -eq 0 ]; then exit 0; fi
exit 10
