#!/bin/bash
# fixtures.sh <profile-dir>: install the goal-9 observer and three control plugins into a desktop profile.
set -e
P="$1"; NM="$P/g9-fixtures"; mkdir -p "$NM" "$P/node_modules"
mk() { mkdir -p "$NM/$1"; printf '{"name":"%s","version":"1.0.0","type":"module","main":"index.js","exports":{".":"./index.js","./package.json":"./package.json"},"dsh":{"bundle":{"patch":"./cordis.patch.yml"}}}\n' "$1" > "$NM/$1/package.json"; printf -- "- insert:\n    - id: %s\n      name: '%s'\n" "$1" "$1" > "$NM/$1/cordis.patch.yml"; cat > "$NM/$1/index.js"; }
mk dsh-g9-observer <<'JS'
import { writeFileSync, renameSync } from 'node:fs'
import { join } from 'node:path'
export const name = 'dsh-g9-observer'
export const inject = ['tools']
const STATES = { 0: 'pending', 1: 'loading', 2: 'active', 3: 'failed', 4: 'disposed' }
export function apply(ctx) {
  const out = process.env.G9_OUT || join(process.env.DSH_HOME || '.', '..', 'g9-observe.json')
  const dump = () => {
    const entries = []
    try {
      for (const e of ctx.loader?.entries?.() ?? []) {
        let disabled = false
        try { disabled = !!e.disabled } catch { disabled = 'throws' }
        const f = e.fiber
        entries.push({ id: e.id, name: e.name ?? e.options?.name, disabled,
          state: f === undefined ? 'no-fiber' : (STATES[f.state] ?? String(f.state)),
          missing: f && f.inject ? Object.keys(f.inject).filter((s) => { try { return f.ctx.get(s) === undefined } catch { return true } }) : [] })
      }
    } catch (error) { entries.push({ error: String(error) }) }
    let tools = []
    try { tools = [...ctx.tools.view().visible.keys()].sort() } catch (error) { tools = ['<error ' + String(error) + '>'] }
    const tmp = out + '.tmp'
    writeFileSync(tmp, JSON.stringify({ at: Date.now(), exec: process.execPath, entries, tools }))
    renameSync(tmp, out)
  }
  const timer = setInterval(dump, 4000)
  ctx.effect(() => () => clearInterval(timer), 'g9 observer timer')
}
JS
mk dsh-g9-good <<'JS'
export const name = 'dsh-g9-good'
export const inject = ['tools']
export function apply(ctx) {
  ctx.tools.register({ name: 'g9_good_echo', description: 'Test tool: echoes text.',
    parameters: { type: 'object', properties: { text: { type: 'string' } }, required: ['text'] },
    output: { schema: { type: 'object', properties: { echoed: { type: 'string' } }, required: ['echoed'] },
      render: (_args, value) => [{ type: 'text', text: value.echoed }] },
    async execute(args) { return { echoed: args.text } } })
}
JS
mk dsh-g9-throws <<'JS'
export const name = 'dsh-g9-throws'
export function apply() { throw new Error('g9 control: apply throws') }
JS
mk dsh-g9-prompt <<'JS'
export const name = 'dsh-g9-prompt'
export const inject = ['systemPrompt']
export function apply(ctx) { ctx.systemPrompt.section({ name: 'g9-control', order: 990, text: 'g9 control section' }) }
JS
python3 - "$P/package.json" <<'PY'
import json, sys
p = sys.argv[1]; d = json.load(open(p))
for n in ["dsh-g9-observer", "dsh-g9-good", "dsh-g9-throws", "dsh-g9-prompt"]:
    d["dependencies"][n] = "link:./g9-fixtures/" + n
    if n not in d["dsh"]["profile"]["bundles"]: d["dsh"]["profile"]["bundles"].append(n)
json.dump(d, open(p, "w"), indent=2)
PY
bash "$HOME/dsh-test/g7_fixtures.sh" "$NM"
python3 - "$P/package.json" <<'PY'
import json, sys
p = sys.argv[1]; d = json.load(open(p))
for n in ["dsh-probe-c-inert", "dsh-probe-c-settings", "dsh-probe-c-tab", "dsh-probe-c-eager", "dsh-probe-c-footer"]:
    d["dependencies"][n] = "link:./g9-fixtures/" + n
    if n not in d["dsh"]["profile"]["bundles"]: d["dsh"]["profile"]["bundles"].append(n)
json.dump(d, open(p, "w"), indent=2)
PY
for d in "$NM"/*; do n=$(basename "$d"); rm -rf "$P/node_modules/$n"; ln -s "../g9-fixtures/$n" "$P/node_modules/$n"; done
