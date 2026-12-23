#!/bin/bash
# probe4_setup.sh <home>: dsh-g9-entryshape reports the loader-entry fields ultracode reads for preset-standard.
set -e
H="$1"; P="$H/profile/home/profiles/desktop"; F="$P/g9-fixtures/dsh-g9-entryshape"
mkdir -p "$F"
printf '{"name":"dsh-g9-entryshape","version":"1.0.0","type":"module","main":"index.js","exports":{".":"./index.js","./package.json":"./package.json"},"dsh":{"bundle":{"patch":"./cordis.patch.yml"}}}\n' > "$F/package.json"
printf -- "- insert:\n    - id: dsh-g9-entryshape\n      name: dsh-g9-entryshape\n" > "$F/cordis.patch.yml"
cat > "$F/index.js" <<'JS'
import { writeFileSync } from 'node:fs'
import { join, basename } from 'node:path'
export const name = 'dsh-g9-entryshape'
export const inject = ['loader', 'agentPresets']
export function apply(ctx) {
  const out = join(process.env.DSH_HOME || '.', '..', 'entryshape-' + basename(process.execPath) + '-' + process.pid + '.json')
  const r = {}
  try {
    const all = [...ctx.loader.entries()]
    r.count = all.length
    const m = all.filter((e) => e.options?.name === '@deepseek-ai/dsh-agent-preset')
    r.presetModuleMatches = m.length
    r.withConfig = all.filter((e) => e.options && e.options.config !== undefined).length
    r.totalConfigBytes = all.reduce((n, e) => { try { return n + (e.options?.config === undefined ? 0 : JSON.stringify(e.options.config).length) } catch { return n } }, 0)
    const kinds = new Set()
    const walk = (v, d) => { if (d > 6 || v === null || typeof v !== 'object') return; const c = v.constructor?.name; if (c && c !== 'Object' && c !== 'Array') kinds.add(c); for (const k of Object.keys(v)) { if (k.startsWith('__')) kinds.add('key:' + k); walk(v[k], d + 1) } }
    for (const e of m) walk(e.options?.config, 0)
    r.presetConfigNodeKinds = [...kinds].sort()
    r.rows = all.filter((e) => String(e.id).endsWith('preset-standard')).map((e) => ({
      id: e.id, keys: Object.keys(e).sort(), optionKeys: e.options ? Object.keys(e.options).sort() : null,
      optionsName: e.options?.name, configType: typeof e.options?.config, configId: e.options?.config?.id,
      pluginsIsArray: Array.isArray(e.options?.config?.plugins), pluginsLength: e.options?.config?.plugins?.length, ctxType: e.ctx === null ? 'null' : typeof e.ctx, disabled: e.disabled,
      baseUrl: e.ctx?.baseUrl === undefined ? 'undefined' : String(e.ctx.baseUrl).replace(process.env.HOME || '~', '<home>'),
    }))
  } catch (error) { r.error = String(error) }
  writeFileSync(out, JSON.stringify(r, null, 1))
}
JS
ln -sfn "../g9-fixtures/dsh-g9-entryshape" "$P/node_modules/dsh-g9-entryshape"
python3 - "$P" <<'PY'
import json, sys, os
p = os.path.join(sys.argv[1], "package.json"); d = json.load(open(p))
d.setdefault("dependencies", {})["dsh-g9-entryshape"] = "link:./g9-fixtures/dsh-g9-entryshape"
b = d.setdefault("dsh", {}).setdefault("profile", {}).setdefault("bundles", [])
if "dsh-g9-entryshape" not in b: b.append("dsh-g9-entryshape")
json.dump(d, open(p, "w"), indent=2)
PY
echo setup4-ok
