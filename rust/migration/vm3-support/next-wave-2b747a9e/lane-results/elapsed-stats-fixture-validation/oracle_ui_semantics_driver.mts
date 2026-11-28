// Oracle execution/extraction driver for wave-10 elapsed+StatsPills validation.
// Executes dependency-free oracle formatting/projection functions directly and
// transcribes the tiny branch-only component decision blocks cited below.
import fs from 'node:fs'
import * as chatLocale from '/Users/devin/repos/deepseek-harness/packages/client/ui-chat/src/client/locale.ts'
import * as conversationLocale from '/Users/devin/repos/deepseek-harness/packages/client/ui-conversation/src/client/locales.ts'
import { formatCacheHitPercent, formatTokens, formatExactTokens } from '/Users/devin/repos/deepseek-harness/packages/client/ui-chat/src/client/chat/token-format.ts'
import { formatRunDuration, formatTokensPerSecond } from '/Users/devin/repos/deepseek-harness/packages/client/ui-chat/src/client/chat/message-chrome.ts'
import { contextOccupancy } from '/Users/devin/repos/deepseek-harness/packages/client/ui-conversation/src/client/context-occupancy.ts'
import { zh as commonZh } from '/Users/devin/repos/deepseek-harness/packages/client/locale/src/locales/zh.ts'
import { en as commonEn } from '/Users/devin/repos/deepseek-harness/packages/client/locale/src/locales/en.ts'
import { ja as commonJa } from '/Users/devin/repos/deepseek-harness/packages/client/locale/src/locales/ja.ts'
import { es as commonEs } from '/Users/devin/repos/deepseek-harness/packages/client/locale/src/locales/es.ts'
import { fr as commonFr } from '/Users/devin/repos/deepseek-harness/packages/client/locale/src/locales/fr.ts'
import { de as commonDe } from '/Users/devin/repos/deepseek-harness/packages/client/locale/src/locales/de.ts'
import { ru as commonRu } from '/Users/devin/repos/deepseek-harness/packages/client/locale/src/locales/ru.ts'
import { pt as commonPt } from '/Users/devin/repos/deepseek-harness/packages/client/locale/src/locales/pt.ts'

const languages = ['zh','en','ja','es','fr','de','ru','pt'] as const
type Lang = typeof languages[number]
const chat: Record<Lang, Record<string,string>> = Object.fromEntries(languages.map(l => [l, (chatLocale as any)[l]])) as any
const conv: Record<Lang, Record<string,string>> = Object.fromEntries(languages.map(l => [l, (conversationLocale as any)[l]])) as any
const common: Record<Lang, Record<string,string>> = { zh: commonZh, en: commonEn, ja: commonJa, es: commonEs, fr: commonFr, de: commonDe, ru: commonRu, pt: commonPt }
function tr(dict: Record<string,string>, key: string, params: Record<string, unknown> = {}): string {
  let out = dict[key] ?? key
  for (const [name, value] of Object.entries(params)) out = out.replaceAll(`{${name}}`, String(value))
  return out
}
const en = (key: string, params: Record<string, unknown> = {}) => tr({ ...common.en, ...chat.en }, key, params)
// Exact transcription of StatsPills.tsx formatDuration lines 155-163 (the TSX
// module itself has unbuilt runtime imports on the shared VM).
function compactDuration(ms: number): string {
  const s = ms / 1000
  if (s < 60) return en('duration.compactSeconds', { seconds: Math.round(s * 10) / 10 })
  const whole = Math.round(s)
  return en('duration.compactMinutes', { minutes: Math.floor(whole / 60), seconds: whole % 60 })
}
// Exact transcription of the label/duration branch in TurnProcessNodeView.tsx lines 20-33.
function turnProcess(status: 'open'|'closed', reason: string|undefined, start: number|undefined, end: number|undefined) {
  if (status !== 'closed') return null
  const stopped = reason === 'aborted' || reason === 'interrupted'
  const elapsedMs = start === undefined || end === undefined ? undefined : Math.max(1000, end - start)
  const durationParts = elapsedMs === undefined || stopped || reason === 'error' ? [] : formatRunDuration(elapsedMs, en as any)
  const duration = durationParts.map(part => part.text).join('')
  const label = stopped ? en('message.stopped')
    : reason === 'error' ? en('message.turnProcess.failed')
    : durationParts.length === 0 ? en('message.turnProcess.worked')
    : en('message.turnProcess.took')
  return { label, durationParts, duration, text: label + duration, stopped: stopped || undefined }
}
// Exact transcription of RunningStatus.tsx label lines 33-36.
function runningLabel(startTime: number|undefined, now: number) {
  return startTime === undefined ? en('chat.deepDiving') : en('chat.deepDivingFor', {
    duration: formatRunDuration(Math.max(1000, now - startTime), en as any).map(part => part.text).join(''),
  })
}
const expected = JSON.parse(fs.readFileSync(process.argv[2], 'utf8'))
const stats = expected.sessionStats
const usage = expected.tokenUsage
const promptSide = usage.uncachedInputTokens + usage.cacheReadTokens + usage.cacheWriteTokens
const cacheHit = formatCacheHitPercent(usage.cacheReadTokens, promptSide, 0)
const speedNumber = stats.decodeTokens / (stats.decodeMs / 1000)
const speed = stats.decodeMs > 0 ? en('message.tokensPerSecond', { tps: formatTokensPerSecond(speedNumber) }) : null
const counts = en('stats.counts', { turns: stats.turns, steps: stats.steps })
const rows: Array<[string,string]> = []
if (stats.llmMs > 0) rows.push([en('stats.dialog.llmTime'), compactDuration(stats.llmMs)])
if (stats.toolMs > 0) rows.push([en('stats.dialog.toolTime'), compactDuration(stats.toolMs)])
if (stats.ttftSteps > 0) rows.push([en('stats.dialog.ttft'), compactDuration(stats.ttftMs / stats.ttftSteps)])
if (speed !== null) rows.push([en('stats.dialog.speed'), speed])
const total = promptSide + usage.outputTokens
const totalText = en('message.turnUsage.count', { count: formatTokens(total, en as any) })
const cacheHitText = cacheHit === null ? null : en('stats.cacheHit', { percent: cacheHit })
const exactCount = (value: number) => en('message.turnUsage.count', { count: formatExactTokens(value, en as any) })
const usageRows: Array<[string,string]> = []
if (cacheHit !== null) usageRows.push([en('message.turnUsage.cacheHit'), `${cacheHit}%`])
usageRows.push([en('message.turnUsage.input'), exactCount(usage.uncachedInputTokens)])
usageRows.push([en('message.turnUsage.cacheRead'), exactCount(usage.cacheReadTokens)])
if (usage.cacheWriteTokens !== 0) usageRows.push([en('message.turnUsage.cacheWrite'), exactCount(usage.cacheWriteTokens)])
usageRows.push([en('message.turnUsage.output'), exactCount(usage.outputTokens)])
const durationMatrix = Object.fromEntries([0,1,999,1000,1001,1999,2886,59000,59999,60000,60001,3599999,3600000,3661000,-500].map(ms => [ms, formatRunDuration(ms, en as any).map(p => ({text:p.text,numeric:p.numeric}))]))
const compactDurationMatrix = Object.fromEntries([0,1,350,420,999,1000,2400,59949,59950,60000,120000].map(ms => [ms, compactDuration(ms)]))
const cacheCases = [[0,0],[0,1000],[1,1000],[499,1000],[500,1000],[999,1000],[1000,1000],[9999,10000],[2816,5861]]
const tokenCases = [0,517,999,1000,1499,1500,9999,12200,99949,99950,100000,477000,999499,999500,999999,1000000,1200000,5976]
const tpsCases = [0,0.04,0.05,9.94,9.95,10,10.04,10.05,67.64705882352941]
const turnCases = {
  completed48s: turnProcess('closed','completed',1000,49000),
  completedSubsecondClampsTo1s: turnProcess('closed','completed',1000,1001),
  completedReversedClampsTo1s: turnProcess('closed','completed',49000,1000),
  maxTokensRetainsElapsed: turnProcess('closed','max-tokens',1000,49000),
  pluginCustomRetainsElapsed: turnProcess('closed','plugin/custom-outcome',1000,49000),
  cancelledAbortedStops: turnProcess('closed','aborted',1000,49000),
  interruptedStops: turnProcess('closed','interrupted',1000,49000),
  failedReplacesElapsed: turnProcess('closed','error',1000,49000),
  missingStartWorked: turnProcess('closed','completed',undefined,49000),
  missingEndWorked: turnProcess('closed','completed',1000,undefined),
  openHidden: turnProcess('open','completed',1000,49000),
}
const runningCases = {
  beforeStartBare: runningLabel(undefined, 5000),
  futureStartClamps1s: runningLabel(6000, 5000),
  justStartedClamps1s: runningLabel(5000, 5000),
  subsecondClamps1s: runningLabel(5000, 5999),
  exact48s: runningLabel(1000, 49000),
  hourMinuteSecond: runningLabel(0, 3661000),
}
const localeKeys = {
  chat: ['message.turnProcess.worked','message.turnProcess.took','message.turnProcess.failed','message.stopped','chat.deepDiving','chat.deepDivingFor','duration.secondUnit','duration.minuteUnit','duration.hourUnit','duration.compactSeconds','duration.compactMinutes','stats.counts','stats.cacheHit','stats.dialog.title','stats.dialog.usageTitle','stats.dialog.llmTime','stats.dialog.toolTime','stats.dialog.ttft','stats.dialog.speed','message.tokensPerSecond','message.turnUsage.count','message.turnUsage.cacheHit','message.turnUsage.input','message.turnUsage.cacheRead','message.turnUsage.cacheWrite','message.turnUsage.output','number.groupSeparator'],
  conversation: ['context.aria','context.used','context.system','context.tools','context.messages'],
  common: ['number.thousand','number.million'],
}
const locales: any = {}
for (const lang of languages) locales[lang] = {
  chat: Object.fromEntries(localeKeys.chat.map(k => [k, chat[lang][k]])),
  conversation: Object.fromEntries(localeKeys.conversation.map(k => [k, conv[lang][k]])),
  common: Object.fromEntries(localeKeys.common.map(k => [k, common[lang][k]])),
}
const occupancyCases = Object.fromEntries(Object.entries({
  projectedPreferred: {pressureTokens:32000,projectedTokens:6000,contextWindow:128000},
  pressureFallback: {pressureTokens:32000,contextWindow:128000},
  zeroProjectedWins: {pressureTokens:32000,projectedTokens:0,contextWindow:128000},
  missingCapacity: {pressureTokens:32000},
  missingNumerator: {contextWindow:128000},
  fullClamp: {pressureTokens:200000,contextWindow:128000},
  halfRoundsUp: {pressureTokens:640,contextWindow:1280},
  zeroWindow: {pressureTokens:1,contextWindow:0},
}).map(([k,v]) => [k, contextOccupancy(v as any)]))
const fixtureTurnWall = expected.elapsed.turns[0].wallMs
console.log(JSON.stringify({
  schema:'dsh.wave10.oracle-ui-semantics.v1',
  refs:{
    turnProcess:'packages/client/ui-chat/src/client/chat/TurnProcessNodeView.tsx:20-33',
    running:'packages/client/ui-chat/src/client/chat/RunningStatus.tsx:33-36',
    statsPills:'packages/client/ui-chat/src/client/chat/StatsPills.tsx:155-163,251-348',
    contextMeter:'packages/client/ui-conversation/src/client/skeleton/ContextMeter.tsx:382-497',
    statDialog:'packages/client/ui-chat/src/client/chat/stat-dialog.ts:30-59'
  },
  fixtureStatsPillsExact:{
    detailed:{
      activity:{segments:[counts,speed].filter(Boolean),text:[counts,speed].filter(Boolean).join(' · '),interactive:rows.length>0,title:en('stats.dialog.title'),titleValue:counts,rows:rows.map(([label,value])=>({label,value}))},
      usage:{segments:[totalText,cacheHitText].filter(Boolean),text:[totalText,cacheHitText].filter(Boolean).join(' · '),interactive:true,title:en('stats.dialog.usageTitle'),titleValue:exactCount(total),rows:usageRows.map(([label,value])=>({label,value}))},
    },
    compact:{activity:speed===null?null:{segments:[speed],text:speed,interactive:false},usage:cacheHitText===null?null:{segments:[cacheHitText],text:cacheHitText,interactive:false}},
    derived:{promptSideTokens:promptSide,cacheHitPercentText:cacheHit,decodeSpeedTpsText:formatTokensPerSecond(speedNumber),ttftAverageCompact:compactDuration(stats.ttftMs/stats.ttftSteps),totalTokens:total,totalText,totalExactText:exactCount(total)}
  },
  fixtureTurnProcess: turnProcess('closed','completed',0,fixtureTurnWall),
  matrices:{runDuration:durationMatrix,compactDuration:compactDurationMatrix,cacheHit:cacheCases.map(([read,prompt])=>({read,prompt,out:formatCacheHitPercent(read,prompt,0)})),tokens:tokenCases.map(v=>({v,compact:formatTokens(v,en as any),exact:formatExactTokens(v,en as any)})),tokensPerSecond:tpsCases.map(v=>({v,out:formatTokensPerSecond(v)})),turnProcess:turnCases,running:runningCases,contextOccupancy:occupancyCases},
  locales,
}, null, 2))
