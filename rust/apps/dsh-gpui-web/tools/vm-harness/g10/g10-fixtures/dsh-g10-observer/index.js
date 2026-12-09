import { writeFileSync, renameSync, appendFileSync, mkdirSync } from 'node:fs'
import { join } from 'node:path'
export const name = 'dsh-g10-observer'
export const inject = ['tools']
const STATES = { 0: 'pending', 1: 'loading', 2: 'active', 3: 'failed', 4: 'disposed' }
export function apply(ctx) {
  const echoOutput = {
    schema: { type: 'object', properties: { echoed: { type: 'string' } }, required: ['echoed'] },
    render: (_args, value) => [{ type: 'text', text: value.echoed }],
  }
  ctx.tools.register({ name: 'g9_good_echo', description: 'Test tool: echoes text.',
    parameters: { type: 'object', properties: { text: { type: 'string' } }, required: ['text'] },
    output: echoOutput,
    async execute(args) { return { echoed: args.text } } })
  ctx.tools.register({ name: 'g10_deferred_echo', description: 'Deferred test tool: echoes text.', deferLoading: true,
    parameters: { type: 'object', properties: { text: { type: 'string' } }, required: ['text'] },
    output: echoOutput,
    async execute(args) { return { echoed: args.text } } })
  ctx.tools.register({ name: 'g10_meta_echo', description: 'Metadata test tool: echoes text.',
    parameters: { type: 'object', properties: { text: { type: 'string' } }, required: ['text'] },
    output: { ...echoOutput,
      presentationMeta: (args, value) => ({ marker: 'g10-meta', echoed: value.echoed, length: value.echoed.length }) },
    async execute(args) { return { echoed: args.text } } })
  const resultsOut = process.env.G10_RESULTS || join(process.env.DSH_HOME || '.', 'g10-results.jsonl')
  ctx.on('tools/result', (exec, result) => {
    try {
      appendFileSync(resultsOut, JSON.stringify({ schema: 'dsh.tool-parity.result/v1', callId: exec.callId, name: exec.name, arguments: exec.arguments, result }) + '\n')
    } catch (error) {
      appendFileSync(resultsOut, JSON.stringify({ schema: 'dsh.tool-parity.observer-error/v1', message: String(error) }) + '\n')
    }
  })
  const out = process.env.G10_OUT || join(process.env.DSH_HOME || '.', 'g10-observe.json')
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
    writeFileSync(tmp, JSON.stringify({ at: Date.now(), entries, tools }))
    renameSync(tmp, out)
  }
  const timer = setInterval(dump, 1000)
  ctx.effect(() => () => clearInterval(timer), 'g10 observer timer')
}
