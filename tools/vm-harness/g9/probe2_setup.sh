#!/bin/bash
# probe2_setup.sh <home>: copy of dsh-g9-probe laid out like a pnpm install (node_modules/.pnpm/<pkg>@<v>/node_modules/<pkg>).
set -e
H="$1"; P="$H/profile/home/profiles/desktop"; SRC="$P/g9-fixtures/dsh-g9-probe"
D="$P/node_modules/.pnpm/dsh-g9-probe2@1.0.0/node_modules/dsh-g9-probe2"
mkdir -p "$D"
sed 's/dsh-g9-probe/dsh-g9-probe2/g' "$SRC/package.json" > "$D/package.json"
sed 's/dsh-g9-probe/dsh-g9-probe2/g' "$SRC/cordis.patch.yml" > "$D/cordis.patch.yml"
sed -e 's/dsh-g9-probe/dsh-g9-probe2/g' -e "s/r.toolsResolve = require.resolve('@deepseek-ai\/dsh-tools')/r.toolsResolve = require.resolve('@deepseek-ai\/dsh-tools'); r.paths = require.resolve.paths('@deepseek-ai\/dsh-tools')/" "$SRC/index.js" > "$D/index.js"
ln -sfn ".pnpm/dsh-g9-probe2@1.0.0/node_modules/dsh-g9-probe2" "$P/node_modules/dsh-g9-probe2"
python3 - "$P" <<'PY'
import json, sys, os
p = os.path.join(sys.argv[1], "package.json"); d = json.load(open(p))
d.setdefault("dependencies", {})["dsh-g9-probe2"] = "1.0.0"
b = d.setdefault("dsh", {}).setdefault("profile", {}).setdefault("bundles", [])
if "dsh-g9-probe2" not in b: b.append("dsh-g9-probe2")
json.dump(d, open(p, "w"), indent=2)
PY
echo setup2-ok
