import { readFileSync } from 'node:fs'
import { sessionStatsProjectionDefinition } from '/Users/devin/repos/deepseek-harness/packages/session/session-stats/src/projection.ts'

const fixture = process.argv[2]
const lines = readFileSync(fixture, 'utf8').trim().split('\n')
let state: any = sessionStatsProjectionDefinition.init()
for (const line of lines.slice(1)) {
  const e = JSON.parse(line)
  if (e.type === 'session') continue
  state = sessionStatsProjectionDefinition.apply(state, { type: e.type, seq: e.seq, time: e.time, data: e.data })
}
const view = {
  turns: state.turns, steps: state.steps, llmMs: state.llmMs, toolMs: state.toolMs,
  ttftMs: state.ttftMs, ttftSteps: state.ttftSteps, decodeMs: state.decodeMs, decodeTokens: state.decodeTokens,
}
console.log(JSON.stringify(view))
