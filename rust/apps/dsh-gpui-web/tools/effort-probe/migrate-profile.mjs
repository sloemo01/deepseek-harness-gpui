#!/usr/bin/env node
/**
 * One-time rewrite of an existing profile: give every DeepSeek-family model
 * that declares reasoning levels on an `openai-completions` route the
 * `compat.thinkingFormat: deepseek` protocol.
 *
 * Without it, pi-ai's OpenAI-style dispatch sends no reasoning field at all for
 * the `off` level, so a gateway that thinks by default keeps thinking. With it,
 * `off` becomes `thinking: {type: "disabled"}` and every other level becomes
 * `thinking: {type: "enabled"}` beside `reasoning_effort` (see `probe.mjs` for
 * the captured bodies).
 *
 * The edit is textual and additive: two lines are inserted at the end of each
 * matching model block, every existing byte is kept, and the file is copied to
 * `<name>.bak-effort-<timestamp>` before it is written. The default is a dry
 * run that prints what it would touch.
 *
 *   node migrate-profile.mjs [--profile <dir>] [--apply]
 */
import { copyFileSync, readFileSync, writeFileSync } from 'node:fs'
import { homedir } from 'node:os'
import { join } from 'node:path'

function parseArgs(argv) {
  const out = { profile: join(homedir(), '.dsh/profiles/desktop'), apply: false }
  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i]
    if (arg === '--profile') out.profile = argv[++i]
    else if (arg === '--apply') out.apply = true
    else throw new Error(`unknown argument ${arg}`)
  }
  return out
}

const args = parseArgs(process.argv.slice(2))
const path = join(args.profile, 'cordis.patch.yml')
const lines = readFileSync(path, 'utf8').split('\n')

const start = lines.findIndex(line => line.trim() === "name: '@deepseek-ai/dsh-llm-pi-ai'")
if (start < 0) throw new Error(`no llm-pi-ai row in ${path}`)

/** One model block: its id, the line range it occupies, and whether it needs the protocol. */
function modelBlocks() {
  const blocks = []
  let provider
  let routeApi
  let inModels = false
  let current
  for (let i = start + 1; i < lines.length; i += 1) {
    const line = lines[i]
    if (/^- id:/.test(line)) break
    const indent = line.length - line.trimStart().length
    const text = line.trim()
    if (/^(#|$)/.test(text)) continue
    if (indent === 6 && text.endsWith(':')) {
      provider = text.slice(0, -1)
      routeApi = undefined
      inModels = false
      continue
    }
    if (indent === 8) {
      const [key, ...rest] = text.split(':')
      inModels = key === 'models'
      if (key === 'api') routeApi = rest.join(':').trim()
      continue
    }
    if (!inModels) continue
    if (indent === 10 && text.startsWith('- id:')) {
      if (current) blocks.push(current)
      current = {
        provider,
        id: text.slice(5).trim(),
        api: routeApi,
        start: i,
        end: i,
        hasLevels: false,
        hasCompat: false,
      }
      continue
    }
    if (!current) continue
    if (indent >= 12) current.end = i
    const [key] = text.split(':')
    if (indent === 12 && key === 'reasoningEfforts') current.hasLevels = true
    if (indent === 12 && key === 'api') current.api = text.slice(text.indexOf(':') + 1).trim()
    if (key === 'compat' || key === 'thinkingFormat') current.hasCompat = true
  }
  if (current) blocks.push(current)
  return blocks
}

const wanted = modelBlocks().filter(block =>
  block.api === 'openai-completions'
  && block.hasLevels
  && !block.hasCompat
  && block.id.toLowerCase().includes('deepseek'))

if (wanted.length === 0) {
  console.log(`${path}: every DeepSeek reasoning model already declares its thinking protocol`)
  process.exit(0)
}

console.log(`${path}: ${wanted.length} model block(s) need compat.thinkingFormat: deepseek`)
for (const block of wanted) {
  console.log(`  ${block.provider} / ${block.id} (lines ${block.start + 1}-${block.end + 1})`)
}

if (!args.apply) {
  console.log('\ndry run; pass --apply to write the file (a timestamped backup is made first)')
  process.exit(0)
}

// Insert from the bottom so earlier line numbers stay valid.
for (const block of [...wanted].sort((a, b) => b.end - a.end)) {
  const indent = ' '.repeat(12)
  lines.splice(block.end + 1, 0, `${indent}compat:`, `${indent}  thinkingFormat: deepseek`)
}

const stamp = new Date().toISOString().replace(/[:.]/g, '-')
const backup = `${path}.bak-effort-${stamp}`
copyFileSync(path, backup)
writeFileSync(path, lines.join('\n'))
console.log(`\nwrote ${path}\nbackup ${backup}`)
