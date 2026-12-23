#!/bin/bash
# probe3_setup.sh <home>: ctxfold's own index.js (from the g9 pnpm store), instrumented, in pnpm layout as dsh-g9-cf.
set -e
H="$1"; P="$H/profile/home/profiles/desktop"
SRC=~/dsh-test/g9/store/v11/files/8a/e268e6e281a7e5c2aa607624ce40d83f7e786795423d19ec7af4190cdef5ef5ef8bbfa97288365b7ab330e62c1fcde60d0c9d306f5891c42eff16f407f550f
D="$P/node_modules/.pnpm/dsh-g9-cf@1.0.0/node_modules/dsh-g9-cf"
mkdir -p "$D"
printf '{"name":"dsh-g9-cf","version":"1.0.0","main":"index.js","exports":{".":"./index.js","./package.json":"./package.json"},"peerDependencies":{"@deepseek-ai/dsh-tools":"*"},"peerDependenciesMeta":{"@deepseek-ai/dsh-tools":{"optional":true}},"dsh":{"bundle":{"patch":"./cordis.patch.yml"}}}\n' > "$D/package.json"
printf -- "- insert:\n    - id: dsh-g9-cf\n      name: dsh-g9-cf\n" > "$D/cordis.patch.yml"
{ cat <<'JS'
const __cfOut = require('node:path').join(process.env.DSH_HOME || '.', '..', 'cf-' + require('node:path').basename(process.execPath) + '-' + process.pid + '.json')
const __cfLog = (k, v) => { let d = {}; try { d = JSON.parse(require('node:fs').readFileSync(__cfOut, 'utf8')) } catch {} d[k] = v; require('node:fs').writeFileSync(__cfOut, JSON.stringify(d, null, 1)) }
__cfLog('exec', process.execPath)
JS
sed -e "s/^} catch (_) { \/\* 可选依赖，缺了也能工作 \*\/ }/} catch (_) { __cfLog('requireError', String(_ \&\& _.message)); __cfLog('requireCode', _ \&\& _.code); __cfLog('requireStack', String(_ \&\& _.stack).split('\\\\n').slice(0, 14)) }\n__cfLog('defineToolIsIdentity', defineTool.toString().length < 60)/" \
    -e "s/^const name = 'dsh-ctxfold'/const name = 'dsh-g9-cf'/" "$SRC"
} > "$D/index.js"
ln -sfn ".pnpm/dsh-g9-cf@1.0.0/node_modules/dsh-g9-cf" "$P/node_modules/dsh-g9-cf"
python3 - "$P" <<'PY'
import json, sys, os
p = os.path.join(sys.argv[1], "package.json"); d = json.load(open(p))
d.setdefault("dependencies", {})["dsh-g9-cf"] = "1.0.0"
b = d.setdefault("dsh", {}).setdefault("profile", {}).setdefault("bundles", [])
if "dsh-g9-cf" not in b: b.append("dsh-g9-cf")
json.dump(d, open(p, "w"), indent=2)
PY
grep -n "__cfLog\|const name" "$D/index.js" | head; node --check "$D/index.js" && echo setup3-ok
