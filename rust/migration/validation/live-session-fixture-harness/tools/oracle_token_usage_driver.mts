import { readFileSync } from 'node:fs'
import { tokenUsageProjectionDefinition } from '/Users/devin/repos/deepseek-harness/packages/llm/token-meter/src/usage-projection.ts'

const fixture = process.argv[2]
const lines = readFileSync(fixture, 'utf8').trim().split('\n')
let state: any = tokenUsageProjectionDefinition.init()
for (const line of lines.slice(1)) {
  const e = JSON.parse(line)
  if (e.type === 'session') continue
  state = tokenUsageProjectionDefinition.apply(state, { type: e.type, seq: e.seq, time: e.time, data: e.data })
}
console.log(JSON.stringify(state.totals))
