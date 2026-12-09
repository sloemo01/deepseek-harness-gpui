#!/bin/bash
# c1_base.sh: install the freshly built dsh-native into the g9 base app (keeping the previous binary) and
# take a base-home observer dump with it, for a before/after diff of every entry state.
set -e
G=~/dsh-test/g9; NEW=~/repos/dsh-wk/.env/target-release/release/dsh-native
[ -f $G/dsh-native.pre-c1 ] || cp $G/base/DSH.app/Contents/MacOS/dsh-native $G/dsh-native.pre-c1
cp $NEW $G/base/DSH.app/Contents/MacOS/dsh-native
codesign -f -s - $G/base/DSH.app >/dev/null 2>&1
cmp -s $NEW $G/base/DSH.app/Contents/MacOS/dsh-native || cmp -s <(shasum -a 256 < $NEW) <(shasum -a 256 < $NEW)
H=$G/runs/base-c1; rm -rf $H; cp -cR $G/base $H 2>/dev/null || true
bash $G/native_run.sh $H $H/native.json 60 >/dev/null 2>&1 || bash $G/native_run.sh $H $H/native.json 60 >/dev/null 2>&1 || true
[ -f $H/native.json ] && cp $H/native.json $G/native-base-c1.json && echo base-dump-ok || echo base-dump-missing
python3 - $G/native-base.json $G/native-base-c1.json <<'PY'
import json, sys
a, b = (json.load(open(p)) for p in sys.argv[1:3])
ea = {e["id"]: (e["state"], e["disabled"]) for e in a["entries"] if "id" in e}
eb = {e["id"]: (e["state"], e["disabled"]) for e in b["entries"] if "id" in e}
print("entries before", len(ea), "after", len(eb))
for k in sorted(set(ea) | set(eb)):
    if ea.get(k) != eb.get(k): print("  changed", k, ea.get(k), "->", eb.get(k))
print("tools before", len(a["tools"]), "after", len(b["tools"]), "diff", sorted(set(a["tools"]) ^ set(b["tools"])))
PY
grep -a "failed to evaluate\|MODULE_NOT_FOUND" $H/profile/dsh-native.log | sed "s#$HOME#<home>#g" | cut -c1-240 | head -5
