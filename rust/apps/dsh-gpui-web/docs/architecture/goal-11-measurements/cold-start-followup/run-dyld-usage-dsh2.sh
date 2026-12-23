#!/bin/sh
set -eu
OUT=/Users/devin/cold-followup-results/dyld-usage2
mkdir -p "$OUT"
BIN=/Users/devin/loader-acceptance-app/DSH.app/Contents/MacOS/dsh-native
for state in cold warm; do
  rm -f "$OUT/$state.json" "$OUT/$state.tracer.err" "$OUT/$state.app.out" "$OUT/$state.app.err"
  sudo -n dyld_usage -j -t 8 dsh-native > "$OUT/$state.json" 2> "$OUT/$state.tracer.err" & tracer=$!
  sleep 0.8
  if [ "$state" = cold ]; then sudo -n /usr/sbin/purge >/dev/null 2>&1 || true; fi
  TMP=$(mktemp -d /tmp/dsh-dyld-usage.XXXXXX)
  DSH_HOME="$TMP/home" DSH_WEB_STATE_DIR="$TMP/web-state" DSH_DESKTOP_USER_DATA_DIR="$TMP/user-data" \
  DSH_DESKTOP_INSTANCE_DIR="$TMP/instance" DSH_DESKTOP_HOST=127.0.0.1 DSH_DESKTOP_RUNTIME_DIR="$TMP/runtime" \
  DSH_RUNTIME_DIR="$TMP/runtime" "$BIN" --launch-trace-quit 20 > "$OUT/$state.app.out" 2> "$OUT/$state.app.err" || true
  wait "$tracer" || true
  rm -rf "$TMP"
  # make the second row warm relative to the first rather than system-idle
  sleep 0.5
done
python3 - <<'PY'
import json, pathlib
out=pathlib.Path('/Users/devin/cold-followup-results/dyld-usage2')
summary={}
for state in ('cold','warm'):
    lines=[x for x in (out/f'{state}.json').read_text().splitlines() if x.strip()]
    events=[]
    for line in lines:
        try:
            row=json.loads(line)
            ev=row.get('event',{})
            if ev.get('type')=='app_launch':events.append(ev)
        except Exception:pass
    vals=[]
    for ev in events:
        try:vals.append((int(ev['end_nano'])-int(ev['start_nano']))/1e6)
        except Exception:pass
    summary[state]={'lines':len(lines),'launch_events':len(events),'launch_ms':vals,'max_ms':max(vals) if vals else None}
(out/'summary.json').write_text(json.dumps(summary,indent=2))
print(json.dumps(summary,indent=2))
PY
