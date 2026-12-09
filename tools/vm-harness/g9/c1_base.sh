#!/bin/bash
# c1_base.sh [before.json] [tag]: install the freshly built dsh-native into the g9 base app (keeping the first
# previous binary as dsh-native.pre-c1), take a base-home observer dump in the default mode and one with
# DSH_PLUGIN_LOAD_MODE=classifier, and diff each entry state against before.json.
set -e
G=~/dsh-test/g9; NEW=~/repos/dsh-wk/.env/target-release/release/dsh-native
BEFORE=${1:-$G/native-base.json}; TAG=${2:-c1}
[ -f $G/dsh-native.pre-c1 ] || cp $G/base/DSH.app/Contents/MacOS/dsh-native $G/dsh-native.pre-c1
cp $NEW $G/base/DSH.app/Contents/MacOS/dsh-native
codesign -f -s - $G/base/DSH.app >/dev/null 2>&1
run() { # run <name> <extra env>
  H=$G/runs/base-$1; rm -rf $H; cp -cR $G/base $H 2>/dev/null || true
  for i in 1 2; do G9_EXTRA_ENV="$2" bash $G/native_run.sh $H $H/native.json 60 >/dev/null 2>&1 && break || true; done
  [ -f $H/native.json ] && cp $H/native.json $G/native-base-$1.json && echo "dump $1 ok" || echo "dump $1 MISSING"
  grep -a "failed to evaluate\|MODULE_NOT_FOUND" $H/profile/dsh-native.log | sed "s#$HOME#<home>#g" | cut -c1-200 | head -3
}
run $TAG ""
run $TAG-classifier "DSH_PLUGIN_LOAD_MODE=classifier"
python3 - $BEFORE $G/native-base-$TAG.json $G/native-base-$TAG-classifier.json <<'PY'
import json, sys
def load(p):
    d = json.load(open(p)); return d, {e["id"]: (e["state"], e["disabled"]) for e in d["entries"] if "id" in e}
(a, ea), (b, eb), (c, ec) = (load(p) for p in sys.argv[1:4])
for label, (d, e) in (("default", (b, eb)), ("classifier", (c, ec))):
    print(label, "entries before", len(ea), "after", len(e))
    for k in sorted(set(ea) | set(e)):
        if ea.get(k) != e.get(k): print("  changed", k, ea.get(k), "->", e.get(k))
    print("  tools diff", sorted(set(a["tools"]) ^ set(d["tools"])))
PY
