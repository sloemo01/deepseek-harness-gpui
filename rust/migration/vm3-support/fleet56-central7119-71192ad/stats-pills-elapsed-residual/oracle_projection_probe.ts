import { sessionStatsProjectionDefinition } from '/Users/devin/repos/deepseek-harness/packages/session/session-stats/src/projection.ts'
type State = ReturnType<typeof sessionStatsProjectionDefinition.init>
const chunk = (time: number, text: string) => ({ type: 'chunk', time, chunk: { type: 'reasoning-delta', index: 0, text } })
const ev = (type: string, time: number, data: any) => ({ type, time, data })
function fold(events: Array<ReturnType<typeof ev>>) {
  let state: State = sessionStatsProjectionDefinition.init()
  for (const event of events) state = sessionStatsProjectionDefinition.apply(state, event as any)
  return sessionStatsProjectionDefinition.wire.view(state)
}
const stream = [chunk(1800, 'x')]
const basic = fold([
  ev('step/start',1000,{turn:1,step:1}),
  ev('assistant/attempt',1100,{turn:1,step:1,stream}),
  ev('assistant/message',4800,{turn:1,step:1,stream,usage:{outputTokens:60}}),
  ev('step/end',4900,{turn:1,step:1}),
])
const messageOnlyNoUsage = fold([
  ev('step/start',1000,{turn:1,step:1}),
  ev('assistant/message',4800,{turn:1,step:1,stream}),
  ev('step/end',4900,{turn:1,step:1}),
])
const toolsAndCancellation = fold([
  ev('step/start',1000,{turn:1,step:1}),
  ev('tool/call',4000,{callId:'root'}),
  ev('tool/call',5000,{callId:'child'}),
  ev('tool/result',5500,{message:{source:{callId:'child'}}}),
  ev('tool/result',7000,{message:{source:{callId:'root'}}}),
  ev('tool/result',7100,{message:{source:{callId:'unmatched'}}}),
  ev('tool/call',7200,{callId:'pending'}),
  ev('turn/end',7300,{turn:1}),
  ev('step/end',7400,{turn:1,step:1}),
])
const fractionalUsage = fold([
  ev('step/start',1000,{turn:1,step:1}),
  ev('assistant/message',4800,{turn:1,step:1,stream,usage:{outputTokens:60.75}}),
  ev('step/end',4900,{turn:1,step:1}),
])
console.log(JSON.stringify({basic,messageOnlyNoUsage,toolsAndCancellation,fractionalUsage},null,2))
