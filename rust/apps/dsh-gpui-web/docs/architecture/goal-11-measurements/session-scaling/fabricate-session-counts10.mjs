import { cp, mkdir, rm, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { constants, zstdCompressSync } from 'node:zlib'

const workspace = '/Users/devin/Documents/deepseek-harness/default-workspace'
const outRoot = '/Users/devin/session-scale10-stores'
const bases = [
  ['none', '/Users/devin/loader-stores/count-0'],
  ['market10', '/Users/devin/plugin10-store-base'],
]
const counts = [1, 2, 3, 4, 10, 20]

function zstd(input) {
  return zstdCompressSync(input, { params: { [constants.ZSTD_c_checksumFlag]: 1 } })
}
function encodeSessionId(raw) {
  let out = ''
  for (let index = 0; index < raw.length; index += 1) {
    const ch = raw[index]
    out += /^[A-Za-z0-9._-]$/.test(ch) && ch !== '~' ? ch : `~${raw.charCodeAt(index).toString(16).toUpperCase().padStart(4, '0')}`
  }
  return out
}
function projectKey(cwd) {
  let readable = ''
  let separator = false
  for (let index = 0; index < cwd.length; index += 1) {
    const ch = cwd[index]
    if (ch === '/' || ch === '\\' || ch === ':') {
      if (!separator) readable += '-'
      separator = true
    } else if (ch !== '~' && /^[A-Za-z0-9._-]$/.test(ch)) {
      readable += ch
      separator = false
    } else {
      readable += `~${cwd.charCodeAt(index).toString(16).toUpperCase().padStart(4, '0')}`
      separator = false
    }
  }
  return `--${(readable.replace(/^-+/, '') || 'root').slice(0, 251)}--`
}
function event(type, data, seq, baseTime, extra = {}) {
  return JSON.stringify({ type, data, seq, time: baseTime + seq * 1000, ...extra })
}
async function writeSession(root, index) {
  const id = `session-00000000-0000-4000-8000-${String(index).padStart(12, '0')}`
  const baseTime = 1700000000000 + index * 100000
  const header = {
    type: 'session', version: 4, id, createdAt: baseTime - 1000, cwd: workspace,
    isSeeded: false, delegationDepth: 0, agentPreset: 'standard',
  }
  const rows = [
    event('turn/start', { turn: 1 }, 0, baseTime),
    event('step/start', { turn: 1, step: 1 }, 1, baseTime),
    event('user/message', {
      content: [{ type: 'text', text: `scaling probe ${index}` }],
      source: { kind: 'user', clientTimeZone: 'UTC' }, role: 'user', id: `message-user-${index}`,
    }, 2, baseTime, { surfaceOp: 'append' }),
    event('assistant/message', {
      turn: 1, step: 1,
      message: {
        role: 'assistant', content: [{ type: 'text', text: `scaling answer ${index}` }],
        source: { kind: 'model', provider: 'fixture', model: 'fixture-1' }, id: `message-assistant-${index}`,
      },
      usage: { inputTokens: 1, outputTokens: 1 }, stream: [],
    }, 3, baseTime, { surfaceOp: 'append' }),
    event('step/end', { turn: 1, step: 1 }, 4, baseTime),
    event('turn/end', { turn: 1, reason: { kind: 'completed' } }, 5, baseTime),
  ]
  const dir = join(root, projectKey(workspace), encodeSessionId(id))
  await mkdir(dir, { recursive: true })
  await writeFile(join(dir, 'session.v4.jsonl.zstd'), Buffer.concat([
    zstd(`${JSON.stringify(header)}\n`),
    zstd(`${rows.join('\n')}\n`),
  ]))
}

await rm(outRoot, { recursive: true, force: true })
await mkdir(outRoot, { recursive: true })
for (const [label, base] of bases) {
  for (const count of counts) {
    const dest = join(outRoot, `${label}-s${count}`)
    await cp(base, dest, { recursive: true, verbatimSymlinks: true })
    await rm(join(dest, 'web-backend', 'sessions'), { recursive: true, force: true })
    await rm(join(dest, 'web-backend', 'session-list-index'), { recursive: true, force: true })
    for (let index = 1; index <= count; index += 1) {
      await writeSession(join(dest, 'web-backend', 'sessions'), index)
    }
    console.log(`${label}-s${count}`)
  }
}
