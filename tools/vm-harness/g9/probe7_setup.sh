#!/bin/bash
# probe7_setup.sh <home>: live round-trip probe — creates a real session and
# exercises the exact sessionController usage patterns of kards-pilot
# (list/prompt/cancel) and claude-code-mode (resolveAgent/state).
set -e
H="$1"; P="$H/profile/home/profiles/desktop"; F="$P/g9-fixtures/dsh-g9-live-probe"
mkdir -p "$F"
cat > "$F/package.json" <<'J'
{"name":"dsh-g9-live-probe","version":"1.0.0","main":"index.js",
 "exports":{".":"./index.js","./package.json":"./package.json"},
 "dsh":{"bundle":{"patch":"./cordis.patch.yml"}}}
J
cat > "$F/cordis.patch.yml" <<'Y'
- insert:
    - id: dsh-g9-live-probe
      name: dsh-g9-live-probe
Y
cat > "$F/index.js" <<'JS'
const { writeFileSync } = require('node:fs')
const { join } = require('node:path')
exports.name = 'dsh-g9-live-probe'
exports.inject = ['sessionController']
exports.apply = function (ctx) {
  const out = (process.env.G9_OUT || join(process.env.DSH_HOME || '.', '..', 'x.json')).replace(/\.json$/, '') + '.live-probe.json'
  const ctl = ctx.sessionController
  const result = { hasService: ctl != null }
  function flush() {
    try { writeFileSync(out, JSON.stringify(result, null, 1)) } catch (err) { console.warn('[g9-live-probe] write failed', err) }
  }
  function record(name, err, value) {
    if (err) {
      result[name] = { error: String((err && err.message) || err), code: err && err.code, details: err && err.details }
    } else {
      result[name] = { value: value === undefined ? null : value }
    }
  }
  async function attempt(remaining) {
    const sig = new AbortController().signal
    // create a real session
    let sessionId = null
    try {
      const created = await ctl.create({})
      sessionId = created && created.sessionId
      record('createLive', null, created)
    } catch (err) {
      record('createLive', err)
      flush()
      if (JSON.stringify(result).includes('temporarily unavailable') && remaining > 0) return setTimeout(() => attempt(remaining - 1), 250)
      return
    }
    if (!sessionId) { result.aborted = 'no sessionId'; flush(); return }
    // kards-pilot pattern: list and inspect fields
    try {
      const list = await ctl.list({}, sig)
      const items = Array.isArray(list && list.items) ? list.items : []
      const mine = items.find((item) => item.sessionId === sessionId) || null
      record('listLive', null, {
        count: items.length,
        mine: mine && {
          sessionId: mine.sessionId, running: mine.running, active: mine.active,
          origin: mine.origin, parentSessionId: mine.parentSessionId,
          keys: Object.keys(mine).sort(),
        },
      })
    } catch (err) { record('listLive', err) }
    // kards-pilot pattern: prompt a real user message into the session
    try {
      const r = await ctl.prompt({
        requestId: `probe-live-${Date.now().toString(36)}`,
        sessionId,
        mode: 'queue',
        content: [{ type: 'text', text: 'probe message — do not answer' }],
        clientTimeZone: 'UTC',
      }, sig)
      record('promptLive', null, r === undefined ? 'returned' : r)
    } catch (err) { record('promptLive', err) }
    // claude-code-mode pattern: state + resolveAgent
    try { const st = await ctl.state({ sessionId }, sig); record('stateLive', null, st) }
    catch (err) { record('stateLive', err) }
    try { const ra = await ctl.resolveAgent(sessionId); record('resolveAgentLive', null, ra && {
      keys: ra && ra.agent ? Object.keys(ra.agent).sort() : null,
      agent: ra && ra.agent ? {
        sessionId: ra.agent.sessionId, running: ra.agent.running, active: ra.agent.active,
      } : null,
    }) }
    catch (err) { record('resolveAgentLive', err) }
    // claude-code-mode pattern: use the resolved agent's session object
    try {
      const ra = result.resolveAgentLive && result.resolveAgentLive.value
      // re-resolve to get the live object (the recorded value is a shape summary)
      const live = await ctl.resolveAgent(sessionId)
      const agent = live && live.agent
      if (!agent || !agent.session) {
        record('agentSessionUse', null, { missing: true })
      } else {
        const sess = agent.session
        const events = typeof sess.snapshotEvents === 'function' ? sess.snapshotEvents() : null
        record('agentSessionUse', null, {
          hasId: typeof sess.id === 'string',
          idMatches: sess.id === sessionId,
          hasSnapshotEvents: typeof sess.snapshotEvents === 'function',
          eventCount: Array.isArray(events) ? events.length : null,
          hasWhenIdle: typeof agent.whenIdle === 'function',
        })
      }
    } catch (err) { record('agentSessionUse', err) }
    // kards-pilot pattern: cancel
    try { const r = await ctl.cancel({ sessionId }); record('cancelLive', null, r === undefined ? 'returned' : r) }
    catch (err) { record('cancelLive', err) }
    // wait short on the live session
    try { const w = await ctl.wait({ sessionId, timeoutMs: 1500 }, sig); record('waitLive', null, w && { keys: Object.keys(w).sort(), records: Array.isArray(w.records) ? w.records.length : null, truncated: w.truncated }) }
    catch (err) { record('waitLive', err) }
    // list again to observe running state after prompt
    try {
      const list = await ctl.list({}, sig)
      const mine = (list.items || []).find((item) => item.sessionId === sessionId)
      record('listAfter', null, { running: mine && mine.running, active: mine && mine.active })
    } catch (err) { record('listAfter', err) }
    flush()
  }
  flush()
  setTimeout(() => attempt(24).catch((err) => { result.probeError = String((err && err.message) || err); flush() }), 400)
}
JS
ln -sfn "../g9-fixtures/dsh-g9-live-probe" "$P/node_modules/dsh-g9-live-probe"
python3 - "$P" <<'PY'
import json, sys, os
p = os.path.join(sys.argv[1], "package.json"); d = json.load(open(p))
d.setdefault("dependencies", {})["dsh-g9-live-probe"] = "link:./g9-fixtures/dsh-g9-live-probe"
b = d.setdefault("dsh", {}).setdefault("profile", {}).setdefault("bundles", [])
if "dsh-g9-live-probe" not in b: b.append("dsh-g9-live-probe")
json.dump(d, open(p, "w"), indent=2)
PY
echo probe7-setup-ok
