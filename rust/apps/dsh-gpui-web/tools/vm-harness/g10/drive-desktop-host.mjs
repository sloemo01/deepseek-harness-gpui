import { readFileSync, writeFileSync } from 'node:fs'
import { randomUUID } from 'node:crypto'
import { join } from 'node:path'

const [logPath, profileDir, sessionCwd, outPath] = process.argv.slice(2)
if (!logPath || !profileDir || !sessionCwd || !outPath) throw new Error('usage: drive-desktop-host.mjs <log> <profile-dir> <session-cwd> <out>')
const text = readFileSync(logPath, 'utf8')
const match = text.match(/\[harness\] ready (http:\/\/[^\s]+)/) ?? text.match(/dsh web: (http:\/\/[^\s]+)/)
if (!match) throw new Error('host ready URL not found in log')
const origin = new URL(match[1]).origin
const secret = readFileSync(join(profileDir, 'g10-desktop-secret'), 'utf8').trim()
const cookie = `dsh-desktop-session=${secret}`
async function rpc(endpoint, args) {
  const response = await fetch(`${origin}/api/${endpoint}`, {
    method: 'POST',
    headers: { 'content-type': 'application/json', cookie },
    body: JSON.stringify({ type: 'client-request', rpcId: `g10-${endpoint}-${randomUUID()}`, method: endpoint, payload: { args } }),
  })
  if (!response.ok) throw new Error(`${endpoint} HTTP ${response.status}: ${await response.text()}`)
  const body = await response.json()
  if (!body.result?.ok) throw new Error(`${endpoint} failed: ${body.result?.error?.code}: ${body.result?.error?.message}`)
  return body.result.value
}
const created = await rpc('session/create', { request: { cwd: sessionCwd } })
const sessionId = created.sessionId
const selected = await rpc('session/selectModel', { request: { sessionId, provider: 'deepseek-official', model: 'deepseek-flash' } })
await rpc('session/prompt', { request: { requestId: `g10-${randomUUID()}`, sessionId, mode: 'queue', content: [{ type: 'text', text: 'Run the scripted tool call.' }] } })
const waited = await rpc('session/wait', { request: { sessionId, timeoutMs: 25000, maxMessages: 30 } })
const events = await rpc('session/events', { request: { address: { kind: 'session', sessionId }, maxMessages: 200 } })
writeFileSync(outPath, JSON.stringify({ sessionId, selected, wait: waited, events }, null, 2))
console.log(JSON.stringify({ sessionId, reason: waited.reason, eventKeys: Object.keys(events) }))
