#!/bin/bash
# probe5_setup.sh <home>: add a sessionController behavioral probe to a g9 home.
# The probe writes structured call outcomes next to the harness observer JSON so
# entry-state alone cannot mask a truthy but methodless service object.
set -e
H="$1"; P="$H/profile/home/profiles/desktop"; F="$P/g9-fixtures/dsh-g9-session-probe"
mkdir -p "$F"
cat > "$F/package.json" <<'J'
{"name":"dsh-g9-session-probe","version":"1.0.0","main":"index.js",
 "exports":{".":"./index.js","./package.json":"./package.json"},
 "dsh":{"bundle":{"patch":"./cordis.patch.yml"}}}
J
cat > "$F/cordis.patch.yml" <<'Y'
- insert:
    - id: dsh-g9-session-probe
      name: dsh-g9-session-probe
Y
cat > "$F/index.js" <<'JS'
const { writeFileSync } = require('node:fs')
const { join } = require('node:path')
exports.name = 'dsh-g9-session-probe'
exports.inject = ['sessionController']
exports.apply = function (ctx) {
  const out = (process.env.G9_OUT || join(process.env.DSH_HOME || '.', '..', 'x.json')).replace(/\.json$/, '') + '.session-probe.json'
  const ctl = ctx.sessionController
  const result = {
    hasService: ctl != null,
    methods: {
      list: typeof (ctl && ctl.list),
      projections: typeof (ctl && ctl.projections),
      rename: typeof (ctl && ctl.rename),
      inspect: typeof (ctl && ctl.inspect),
    },
  }
  function flush() {
    try { writeFileSync(out, JSON.stringify(result, null, 1)) } catch (err) { console.warn('[g9-session-probe] write failed', err) }
  }
  async function attempt(remaining) {
    try {
      result.list = await ctl.list({}, new AbortController().signal)
    } catch (err) {
      result.listError = String((err && err.message) || err)
    }
    try {
      result.projectionsMissing = await ctl.projections({ sessionId: 'dsh-g9-session-probe-missing' }, new AbortController().signal)
    } catch (err) {
      result.projectionsError = String((err && err.message) || err)
    }
    try {
      result.renameMissing = await ctl.rename({ sessionId: 'dsh-g9-session-probe-missing', title: 'dsh g9 session probe' }, new AbortController().signal)
      result.renameReturned = true
    } catch (err) {
      result.renameError = String((err && err.message) || err)
    }
    flush()
    const temporary = [result.listError, result.projectionsError, result.renameError].join('\n').includes('temporarily unavailable')
    if (temporary && remaining > 0) setTimeout(() => attempt(remaining - 1), 250)
  }
  flush()
  setTimeout(() => attempt(24).catch((err) => {
    result.probeError = String((err && err.message) || err)
    flush()
  }), 250)
}
JS
ln -sfn "../g9-fixtures/dsh-g9-session-probe" "$P/node_modules/dsh-g9-session-probe"
python3 - "$P" <<'PY'
import json, sys, os
p = os.path.join(sys.argv[1], "package.json"); d = json.load(open(p))
d.setdefault("dependencies", {})["dsh-g9-session-probe"] = "link:./g9-fixtures/dsh-g9-session-probe"
b = d.setdefault("dsh", {}).setdefault("profile", {}).setdefault("bundles", [])
if "dsh-g9-session-probe" not in b: b.append("dsh-g9-session-probe")
json.dump(d, open(p, "w"), indent=2)
PY
echo setup-ok
