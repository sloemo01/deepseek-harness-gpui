#!/usr/bin/env node
/**
 * Print the request body pi-ai builds for one model at every reasoning level.
 *
 * The body is captured through pi-ai's own `onPayload` hook, which fires after
 * `buildParams` has assembled the request and before any network call, so the
 * output is the exact JSON that would leave DSH. No credential is read: the
 * client is constructed with a placeholder key and never called.
 *
 * Model objects are materialized the way `@deepseek-ai/dsh-llm-pi-ai`'s
 * `catalog.ts` materializes a profile entry (`resolveModelReasoning` and
 * `resolveModelCompat`): a model whose id the installed pi-ai catalog does not
 * describe carries `provider`, `baseUrl`, `api`, the declared reasoning levels
 * mapped to `thinkingLevelMap`, and whatever `compat` the entry declares.
 *
 *   node probe.mjs [--profile <profile dir>] [--provider <key>] [--model <id>]...
 *
 * Defaults to the installed app's pi-ai and the desktop profile of the current
 * home. Every provider/model pair it finds with declared `reasoningEfforts` is
 * printed for: the entry as written, and the same entry with
 * `compat.thinkingFormat: "deepseek"`.
 */
import { readFileSync } from 'node:fs'
import { homedir } from 'node:os'
import { join } from 'node:path'
import { pathToFileURL } from 'node:url'

const PI_AI = process.env.DSH_PI_AI_MODULE
  ?? '/Applications/DSH.app/Contents/Resources/node_modules/@earendil-works/pi-ai/dist/api/openai-completions.js'

/** Levels dispatch knows, in escalation order. */
const LEVELS = ['off', 'minimal', 'low', 'medium', 'high', 'xhigh', 'max']

function parseArgs(argv) {
  const out = { profile: join(homedir(), '.dsh/profiles/desktop'), provider: undefined, models: [] }
  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i]
    if (arg === '--profile') out.profile = argv[++i]
    else if (arg === '--provider') out.provider = argv[++i]
    else if (arg === '--model') out.models.push(argv[++i])
    else throw new Error(`unknown argument ${arg}`)
  }
  return out
}

/**
 * Read the `llm-pi-ai` row's providers from a profile patch, without any
 * credential: the YAML subset used here is indentation-based and the script
 * only accepts the keys it needs, so a key line is skipped, never parsed.
 */
function readProviders(profileDirectory) {
  const path = join(profileDirectory, 'cordis.patch.yml')
  const lines = readFileSync(path, 'utf8').split('\n')
  const start = lines.findIndex(line => line.trim() === "name: '@deepseek-ai/dsh-llm-pi-ai'")
  if (start < 0) throw new Error(`no llm-pi-ai row in ${path}`)
  const providers = {}
  let provider
  let model
  let inModels = false
  let sub
  for (let i = start + 1; i < lines.length; i += 1) {
    const line = lines[i]
    if (/^- id:/.test(line)) break
    const indent = line.length - line.trimStart().length
    const text = line.trim()
    if (/^(#|$)/.test(text)) continue
    if (indent === 6 && text.endsWith(':')) {
      provider = text.slice(0, -1)
      providers[provider] = { models: [] }
      model = undefined
      inModels = false
      continue
    }
    if (!provider) continue
    if (indent === 8) {
      const [key, ...rest] = text.split(':')
      inModels = key === 'models'
      if (!inModels) providers[provider][key] = rest.join(':').trim()
      continue
    }
    if (!inModels) continue
    if (indent === 10 && text.startsWith('- id:')) {
      model = { id: text.slice(5).trim() }
      sub = undefined
      providers[provider].models.push(model)
      continue
    }
    if (!model) continue
    const [key, ...rest] = text.split(':')
    const value = rest.join(':').trim()
    const scalar = value === '' || value === 'null' ? null : value
    if (indent === 12 && key === 'reasoningEfforts') {
      model.reasoningEfforts = {}
      sub = 'efforts'
      continue
    }
    if (indent === 12 && key === 'compat') {
      model.compat = {}
      sub = 'compat'
      continue
    }
    if (indent === 14 && sub === 'efforts') {
      model.reasoningEfforts[key] = scalar
      continue
    }
    if (indent === 14 && sub === 'compat') {
      model.compat[key] = scalar
      continue
    }
    if (indent === 12) {
      model[key] = scalar
      sub = undefined
    }
  }
  return providers
}

/** `resolveModelReasoning` from the adapter: declared levels become `thinkingLevelMap`. */
function reasoningOf(entry) {
  const efforts = entry.reasoningEfforts
  if (efforts === undefined) return { reasoning: false }
  const map = {}
  for (const level of LEVELS) {
    const wire = efforts[level]
    if (wire === undefined) map[level] = null
    else if (wire !== null) map[level] = wire
    // A declared `off` with no value stays absent: pi-ai reads absence as
    // "supported, send nothing".
  }
  return { reasoning: true, thinkingLevelMap: map }
}

/** Materialize one profile entry as a pi-ai `Model<'openai-completions'>`. */
function modelOf(provider, route, entry, { thinkingFormat } = {}) {
  const base = {
    id: entry.id,
    name: entry.name ?? entry.id,
    api: route.api ?? 'openai-completions',
    provider,
    baseUrl: route.baseURL,
    input: ['text', 'image'],
    cost: { input: 0, output: 0, cacheRead: 0, cacheWrite: 0 },
    contextWindow: Number(entry.contextWindow ?? 128000),
    maxTokens: Number(entry.maxTokens ?? 8192),
    ...reasoningOf(entry),
  }
  // The profile's own compat block wins; `--thinkingFormat` shapes the other
  // variant without editing the profile.
  if (entry.compat !== undefined) base.compat = { ...entry.compat }
  if (thinkingFormat !== undefined) base.compat = { ...base.compat, thinkingFormat }
  return base
}

/** The body pi-ai would send, captured before the HTTP call. */
async function bodyFor(piAi, model, level) {
  let captured
  const options = { apiKey: 'probe-no-credential', onPayload: (params) => { captured = params; throw new Error('captured') } }
  if (level !== 'default') options.reasoning = level
  const context = { messages: [{ role: 'user', content: [{ type: 'text', text: 'Find all integer solutions.' }] }] }
  const stream = piAi.streamSimple(model, context, options)
  // Drain the stream so the request builder runs to completion.
  try { for await (const _ of stream) { /* captured */ } } catch { /* the payload hook aborts the call */ }
  if (captured === undefined) throw new Error(`no payload captured for level ${level}`)
  const interesting = ['model', 'stream', 'thinking', 'reasoning_effort', 'output_config', 'thinking_token_budget', 'max_tokens']
  const body = {}
  for (const key of interesting) if (captured[key] !== undefined) body[key] = captured[key]
  return body
}

async function main() {
  const args = parseArgs(process.argv.slice(2))
  const piAi = await import(pathToFileURL(PI_AI).href)
  const providers = readProviders(args.profile)
  const rows = []
  for (const [provider, route] of Object.entries(providers)) {
    if (args.provider !== undefined && provider !== args.provider) continue
    for (const entry of route.models) {
      if (entry.reasoningEfforts === undefined) continue
      if (args.models.length > 0 && !args.models.includes(entry.id)) continue
      rows.push({ provider, route, entry })
    }
  }
  if (rows.length === 0) throw new Error('no model with declared reasoningEfforts matched')
  if (process.env.EFFORT_PROBE_DEBUG === '1') for (const row of rows) console.log('DEBUG', JSON.stringify(row.entry))
  console.log(`pi-ai: ${PI_AI}`)
  console.log(`profile: ${args.profile}`)
  for (const { provider, route, entry } of rows) {
    for (const [label, thinkingFormat] of [['as written', undefined], ['compat.thinkingFormat=deepseek', 'deepseek']]) {
      const model = modelOf(provider, route, entry, { thinkingFormat })
      console.log(`\n## ${provider} / ${entry.id} — ${label}`)
      for (const level of ['default', ...LEVELS]) {
        let body
        try { body = await bodyFor(piAi, model, level) } catch (error) {
          console.log(`  ${level.padEnd(8)} ERROR ${error.message}`)
          continue
        }
        console.log(`  ${level.padEnd(8)} ${JSON.stringify(body)}`)
      }
    }
  }
}

await main()
