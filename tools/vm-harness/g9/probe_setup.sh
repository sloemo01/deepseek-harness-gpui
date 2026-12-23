#!/bin/bash
# probe_setup.sh <home>: add the dsh-g9-probe fixture (CommonJS, module-resolution probe) to a g9 home.
set -e
H="$1"; P="$H/profile/home/profiles/desktop"; F="$P/g9-fixtures/dsh-g9-probe"
mkdir -p "$F"
cat > "$F/package.json" <<'J'
{"name":"dsh-g9-probe","version":"1.0.0","main":"index.js",
 "exports":{".":"./index.js","./package.json":"./package.json"},
 "peerDependencies":{"@deepseek-ai/dsh-tools":"*"},
 "peerDependenciesMeta":{"@deepseek-ai/dsh-tools":{"optional":true}},
 "dsh":{"bundle":{"patch":"./cordis.patch.yml"}}}
J
cat > "$F/cordis.patch.yml" <<'Y'
- insert:
    - id: dsh-g9-probe
      name: dsh-g9-probe
      config:
        anchor: !!js "String(baseUrl)"
        selfFromAnchor: !!js "(() => { try { return process.getBuiltinModule('node:module').createRequire(baseUrl).resolve('dsh-g9-probe/package.json') } catch (e) { return 'ERR ' + (e.code || e.message) } })()"
        fromProfileProduct: !!js "(() => { try { return process.getBuiltinModule('node:module').createRequire(process.env.DSH_HOME + '/profiles/desktop/').resolve('@deepseek-ai/dsh-agent-preset/package.json') } catch (e) { return 'ERR ' + (e.code || e.message) } })()"
        fromProfileSelf: !!js "(() => { try { return process.getBuiltinModule('node:module').createRequire(process.env.DSH_HOME + '/profiles/desktop/').resolve('dsh-g9-probe/package.json') } catch (e) { return 'ERR ' + (e.code || e.message) } })()"
Y
cat > "$F/index.js" <<'JS'
const { writeFileSync } = require('node:fs')
const { join } = require('node:path')
exports.name = 'dsh-g9-probe'
exports.apply = function (ctx, config) {
  const r = { exec: process.execPath, node: process.version, config }
  try { const m = require('@deepseek-ai/dsh-tools'); r.toolsRequire = typeof (m && m.defineTool) } catch (e) { r.toolsRequire = 'ERR ' + (e.code || '') + ' ' + String(e.message).split('\n')[0] }
  try { r.toolsResolve = require.resolve('@deepseek-ai/dsh-tools') } catch (e) { r.toolsResolve = 'ERR ' + (e.code || '') }
  try { r.selfResolve = require.resolve('dsh-g9-probe/package.json') } catch (e) { r.selfResolve = 'ERR ' + (e.code || '') }
  const out = (process.env.G9_OUT || join(process.env.DSH_HOME || '.', '..', 'x.json')).replace(/\.json$/, '') + '.probe.json'
  writeFileSync(out, JSON.stringify(r, null, 1))
}
JS
ln -sfn "../g9-fixtures/dsh-g9-probe" "$P/node_modules/dsh-g9-probe"
python3 - "$P" <<'PY'
import json, sys, os
p = os.path.join(sys.argv[1], "package.json"); d = json.load(open(p))
d.setdefault("dependencies", {})["dsh-g9-probe"] = "link:./g9-fixtures/dsh-g9-probe"
b = d.setdefault("dsh", {}).setdefault("profile", {}).setdefault("bundles", [])
if "dsh-g9-probe" not in b: b.append("dsh-g9-probe")
json.dump(d, open(p, "w"), indent=2)
PY
echo setup-ok
