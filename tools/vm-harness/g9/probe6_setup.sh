#!/bin/bash
# probe6_setup.sh <home>: batch-A behavioral probe — prompt/cancel/fork/create/search
# validation and error-shape parity for the sessionController worker surface.
set -e
H="$1"; P="$H/profile/home/profiles/desktop"; F="$P/g9-fixtures/dsh-g9-batcha-probe"
mkdir -p "$F"
cat > "$F/package.json" <<'J'
{"name":"dsh-g9-batcha-probe","version":"1.0.0","main":"index.js",
 "exports":{".":"./index.js","./package.json":"./package.json"},
 "dsh":{"bundle":{"patch":"./cordis.patch.yml"}}}
J
cat > "$F/cordis.patch.yml" <<'Y'
- insert:
    - id: dsh-g9-batcha-probe
      name: dsh-g9-batcha-probe
Y
cat > "$F/index.js" <<'JS'
const { writeFileSync } = require('node:fs')
const { join } = require('node:path')
exports.name = 'dsh-g9-batcha-probe'
exports.inject = ['sessionController']
exports.apply = function (ctx) {
  const out = (process.env.G9_OUT || join(process.env.DSH_HOME || '.', '..', 'x.json')).replace(/\.json$/, '') + '.batcha-probe.json'
  const ctl = ctx.sessionController
  const result = {
    hasService: ctl != null,
    surface: ctl ? Object.keys(ctl).sort() : [],
  }
  function flush() {
    try { writeFileSync(out, JSON.stringify(result, null, 1)) } catch (err) { console.warn('[g9-batcha-probe] write failed', err) }
  }
  function record(name, err, value) {
    if (err) {
      result[name] = {
        error: String((err && err.message) || err),
        code: err && err.code,
        details: err && err.details,
      }
    } else {
      result[name] = { value: value === undefined ? null : value }
    }
  }
  async function attempt(remaining) {
    const sig = new AbortController().signal
    // prompt validation: whitespace-only content is a bad-request in the oracle
    try { await ctl.prompt({ requestId: 'probe-r1', sessionId: 'dsh-g9-probe-missing', mode: 'queue', content: [{ type: 'text', text: '   ' }] }, sig); record('promptWhitespace', null, 'returned') }
    catch (err) { record('promptWhitespace', err) }
    // prompt to a missing session with real content
    try { await ctl.prompt({ requestId: 'probe-r2', sessionId: 'dsh-g9-probe-missing', mode: 'queue', content: [{ type: 'text', text: 'hello probe' }] }, sig); record('promptMissing', null, 'returned') }
    catch (err) { record('promptMissing', err) }
    // prompt with invalid timezone
    try { await ctl.prompt({ requestId: 'probe-r3', sessionId: 'dsh-g9-probe-missing', mode: 'queue', content: [{ type: 'text', text: 'hello probe' }], clientTimeZone: 'Not/AZone' }, sig); record('promptBadZone', null, 'returned') }
    catch (err) { record('promptBadZone', err) }
    // cancel a missing session
    try { await ctl.cancel({ sessionId: 'dsh-g9-probe-missing' }); record('cancelMissing', null, 'returned') }
    catch (err) { record('cancelMissing', err) }
    // fork a missing session
    try { await ctl.fork({ sessionId: 'dsh-g9-probe-missing' }); record('forkMissing', null, 'returned') }
    catch (err) { record('forkMissing', err) }
    // create + search + page + events round trip
    try { const v = await ctl.create({}); record('createEmpty', null, v) }
    catch (err) { record('createEmpty', err) }
    try { const v = await ctl.search({ query: 'probe-nonexistent-xyzzy' }, sig); record('searchEmpty', null, v) }
    catch (err) { record('searchEmpty', err) }
    try { const v = await ctl.page({ address: { kind: 'session', sessionId: 'dsh-g9-probe-missing' } }, sig); record('pageMissing', null, v) }
    catch (err) { record('pageMissing', err) }
    try { const v = await ctl.modelCatalog(); record('modelCatalog', null, v) }
    catch (err) { record('modelCatalog', err) }
    // state on a missing session
    try { const v = await ctl.state({ sessionId: 'dsh-g9-probe-missing' }, sig); record('stateMissing', null, v) }
    catch (err) { record('stateMissing', err) }
    // events on a missing session
    try { const v = await ctl.events({ address: { kind: 'session', sessionId: 'dsh-g9-probe-missing' } }, sig); record('eventsMissing', null, v) }
    catch (err) { record('eventsMissing', err) }
    // state + wait on a freshly created session
    try {
      const created = result.createEmpty && result.createEmpty.value
      const sid = created && created.sessionId
      if (sid) {
        const st = await ctl.state({ sessionId: sid }, sig)
        record('stateLive', null, st)
        try { const w = await ctl.wait({ sessionId: sid, timeoutMs: 1200 }, sig); record('waitLive', null, w) }
        catch (err) { record('waitLive', err) }
      } else {
        result.stateLive = { skipped: 'no created session' }
      }
    } catch (err) { record('stateLive', err) }
    // wait on a missing session, short timeout
    try { const v = await ctl.wait({ sessionId: 'dsh-g9-probe-missing', timeoutMs: 400 }, sig); record('waitMissing', null, v) }
    catch (err) { record('waitMissing', err) }
    // initializeDefaultModel: outcome depends on configured keys + catalog,
    // identical on both sides in the same home
    try { const v = await ctl.initializeDefaultModel(); record('initDefaultModel', null, v === undefined ? 'returned' : v) }
    catch (err) { record('initDefaultModel', err) }
    flush()
    const temporary = JSON.stringify(result).includes('temporarily unavailable')
    if (temporary && remaining > 0) setTimeout(() => attempt(remaining - 1), 250)
  }
  flush()
  setTimeout(() => attempt(24).catch((err) => {
    result.probeError = String((err && err.message) || err)
    flush()
  }), 250)
}
JS
ln -sfn "../g9-fixtures/dsh-g9-batcha-probe" "$P/node_modules/dsh-g9-batcha-probe"
python3 - "$P" <<'PY'
import json, sys, os
p = os.path.join(sys.argv[1], "package.json"); d = json.load(open(p))
d.setdefault("dependencies", {})["dsh-g9-batcha-probe"] = "link:./g9-fixtures/dsh-g9-batcha-probe"
b = d.setdefault("dsh", {}).setdefault("profile", {}).setdefault("bundles", [])
if "dsh-g9-batcha-probe" not in b: b.append("dsh-g9-batcha-probe")
json.dump(d, open(p, "w"), indent=2)
PY
echo probe6-setup-ok
