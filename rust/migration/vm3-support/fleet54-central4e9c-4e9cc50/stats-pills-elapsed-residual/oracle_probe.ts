import { assistantStepReading } from '/Users/devin/repos/deepseek-harness/packages/client/ui-chat/src/client/contract/turn-metrics.ts'
import { formatCacheHitPercent, formatTokens, formatExactTokens } from '/Users/devin/repos/deepseek-harness/packages/client/ui-chat/src/client/chat/token-format.ts'
import { contextOccupancy } from '/Users/devin/repos/deepseek-harness/packages/client/ui-conversation/src/client/context-occupancy.ts'
const t = (key: string, params: Record<string, unknown> = {}) => {
  if (key === 'number.thousand') return `${params.value}K`
  if (key === 'number.million') return `${params.value}M`
  if (key === 'number.groupSeparator') return ','
  return key
}
const cacheCases: Array<[number, number]> = [[986,14],[991,9],[9949,51],[995,5],[9994,6],[9995,5],[19991,9],[19997,3],[19999,1],[39999,1],[Number.MAX_SAFE_INTEGER-1,1],[10000,0]]
const contextCases = [
 {pressureTokens:32000,projectedTokens:6000,contextWindow:128000},
 {pressureTokens:32000,contextWindow:128000},
 {pressureTokens:300000,contextWindow:128000},
 {pressureTokens:0,contextWindow:128000},
 {pressureTokens:0,contextWindow:0},
]
function encode(value: unknown): unknown {
  if (typeof value === 'number' && Number.isNaN(value)) return 'NaN'
  if (value && typeof value === 'object' && !Array.isArray(value)) return Object.fromEntries(Object.entries(value as Record<string,unknown>).map(([k,v])=>[k,encode(v)]))
  return value
}
console.log(JSON.stringify({
  assistant_missing_step_start: assistantStepReading({timing:{stepStartTime:null,firstTokenTime:1800,completedTime:4800},usage:{outputTokens:60}} as any),
  assistant_with_step_start: assistantStepReading({timing:{stepStartTime:1000,firstTokenTime:1800,completedTime:4800},usage:{outputTokens:60}} as any),
  cache: cacheCases.map(([cache,uncached])=>({cache,uncached,result:formatCacheHitPercent(cache,cache+uncached,0)})),
  tokens: [517,12240,517000,1230000].map(value=>({value,compact:formatTokens(value,t as any),exact:formatExactTokens(value,t as any)})),
  context: contextCases.map(input=>({input,result:encode(contextOccupancy(input as any))})),
}, null, 2))
