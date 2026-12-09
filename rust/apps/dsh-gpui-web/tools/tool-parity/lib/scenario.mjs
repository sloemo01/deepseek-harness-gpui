/** Scenario JSONL parsing and validation for `dsh.tool-parity.scenario/v1`. */

import { isPlainObject, parseJsonPath } from './json-path.mjs'
import { readJsonlFile } from './jsonl.mjs'
import { normalizeNormalizationRule } from './normalize.mjs'

export const SCENARIO_SCHEMA = 'dsh.tool-parity.scenario/v1'
export const DEFAULT_DURABLE_EVENT_TYPES = ['tool/call', 'tool/result']

export class ScenarioError extends Error {
  constructor(message) {
    super(message)
    this.name = 'ScenarioError'
  }
}

function assertNoUnknownKeys(value, allowed, label, errors) {
  for (const key of Object.keys(value)) {
    if (!allowed.has(key)) errors.push(`${label} has unknown key ${JSON.stringify(key)}`)
  }
}

function booleanOption(value, key, label, errors) {
  if (value !== undefined && typeof value !== 'boolean') errors.push(`${label}.${key} must be boolean`)
}

function stringArray(value, label, errors, { nonempty = true } = {}) {
  if (!Array.isArray(value) || (nonempty && value.length === 0)) {
    errors.push(`${label} must be a ${nonempty ? 'nonempty ' : ''}array of strings`)
    return []
  }
  const out = []
  const seen = new Set()
  value.forEach((item, index) => {
    if (typeof item !== 'string' || item.length === 0) {
      errors.push(`${label}[${index}] must be a nonempty string`)
    } else if (seen.has(item)) {
      errors.push(`${label}[${index}] duplicates ${JSON.stringify(item)}`)
    } else {
      seen.add(item)
      out.push(item)
    }
  })
  return out
}

function normalizePrefixEntries(entries, kind, keyName, errors) {
  const rules = []
  entries.forEach((entry, index) => {
    if (typeof entry === 'string') {
      rules.push({ kind, paths: [entry] })
      return
    }
    if (!isPlainObject(entry)) {
      errors.push(`compare.normalization.${keyName}[${index}] must be a path string or object`)
      return
    }
    const paths = entry.paths ?? (entry.path !== undefined ? [entry.path] : undefined)
    if (!Array.isArray(paths) || paths.length === 0 || paths.some(path => typeof path !== 'string')) {
      errors.push(`compare.normalization ${kind} entry ${index + 1} must declare nonempty string paths`)
      return
    }
    rules.push({
      kind,
      paths,
      ...(entry.replacement !== undefined ? { replacement: entry.replacement } : {}),
      ...(entry.oraclePrefix !== undefined ? { oraclePrefix: entry.oraclePrefix } : {}),
      ...(entry.nativePrefix !== undefined ? { nativePrefix: entry.nativePrefix } : {}),
      ...(entry.oracle !== undefined ? { oracle: entry.oracle } : {}),
      ...(entry.native !== undefined ? { native: entry.native } : {}),
    })
  })
  return rules
}

function normalizationRules(raw, errors) {
  if (raw === undefined) return []
  if (!isPlainObject(raw)) {
    errors.push('compare.normalization must be an object')
    return []
  }
  const allowed = new Set([
    'rules',
    'ids',
    'jobIds',
    'job-ids',
    'timestamps',
    'seqs',
    'homePrefixes',
    'home-prefixes',
    'workspacePrefixes',
    'workspace-prefixes',
  ])
  for (const key of Object.keys(raw)) {
    if (!allowed.has(key)) errors.push(`compare.normalization has unknown key ${JSON.stringify(key)}`)
  }
  const rules = []
  for (const [key, kind] of [['ids', 'ids'], ['jobIds', 'job-ids'], ['job-ids', 'job-ids'], ['timestamps', 'timestamps'], ['seqs', 'seqs']]) {
    if (raw[key] !== undefined) {
      const paths = stringArray(raw[key], `compare.normalization.${key}`, errors)
      if (paths.length > 0) rules.push({ kind, paths })
    }
  }
  for (const [key, kind] of [
    ['homePrefixes', 'home-prefix'],
    ['home-prefixes', 'home-prefix'],
    ['workspacePrefixes', 'workspace-prefix'],
    ['workspace-prefixes', 'workspace-prefix'],
  ]) {
    if (raw[key] !== undefined) {
      if (!Array.isArray(raw[key])) errors.push(`compare.normalization.${key} must be an array`)
      else rules.push(...normalizePrefixEntries(raw[key], kind, key, errors))
    }
  }
  if (raw.rules !== undefined) {
    if (!Array.isArray(raw.rules)) errors.push('compare.normalization.rules must be an array')
    else rules.push(...raw.rules)
  }

  const validated = []
  rules.forEach((rule, index) => {
    try {
      const normalized = normalizeNormalizationRule(rule, index)
      // Validate selector syntax now, while keeping original string paths so the
      // comparator does not conflate pattern objects with user configuration.
      for (const path of rule.paths) {
        try {
          parseJsonPath(path)
        } catch (error) {
          throw new Error(`normalization rule ${index + 1} path ${JSON.stringify(path)}: ${error instanceof Error ? error.message : String(error)}`)
        }
      }
      validated.push({ ...rule, kind: normalized.kind })
    } catch (error) {
      errors.push(error instanceof Error ? error.message : String(error))
    }
  })
  return validated
}

function parseDurableEvents(compare, errors) {
  const raw = compare.durableEvents
  let enabled = false
  let types
  let strictOrder
  let onlyScenarioCallIds
  if (raw === true) {
    enabled = true
  } else if (raw === false || raw === undefined) {
    enabled = false
  } else if (isPlainObject(raw)) {
    assertNoUnknownKeys(raw, new Set(['enabled', 'types', 'strictOrder', 'onlyScenarioCallIds']), 'compare.durableEvents', errors)
    enabled = raw.enabled !== false
    if (raw.enabled !== undefined && typeof raw.enabled !== 'boolean') errors.push('compare.durableEvents.enabled must be boolean')
    if (raw.types !== undefined) types = stringArray(raw.types, 'compare.durableEvents.types', errors)
    if (raw.strictOrder !== undefined) {
      if (typeof raw.strictOrder !== 'boolean') errors.push('compare.durableEvents.strictOrder must be boolean')
      else strictOrder = raw.strictOrder
    }
    if (raw.onlyScenarioCallIds !== undefined) {
      if (typeof raw.onlyScenarioCallIds !== 'boolean') errors.push('compare.durableEvents.onlyScenarioCallIds must be boolean')
      else onlyScenarioCallIds = raw.onlyScenarioCallIds
    }
  } else {
    errors.push('compare.durableEvents must be boolean or an object')
  }
  if (compare.eventTypes !== undefined) types = stringArray(compare.eventTypes, 'compare.eventTypes', errors)
  if (compare.strictEventOrder !== undefined) {
    if (typeof compare.strictEventOrder !== 'boolean') errors.push('compare.strictEventOrder must be boolean')
    else strictOrder = compare.strictEventOrder
  }
  types ??= [...DEFAULT_DURABLE_EVENT_TYPES]
  strictOrder ??= true
  onlyScenarioCallIds ??= true
  if (!enabled && compare.eventTypes !== undefined) errors.push('compare.eventTypes is meaningless when durableEvents is disabled')
  return { enabled, types, strictOrder, onlyScenarioCallIds }
}

function validateCompare(raw, errors) {
  if (!isPlainObject(raw)) {
    errors.push('compare must be an object')
    return null
  }
  assertNoUnknownKeys(raw, new Set([
    'results',
    'batch',
    'durableEvents',
    'eventTypes',
    'strictEventOrder',
    'normalization',
    'redaction',
    'maxDiffs',
  ]), 'compare', errors)
  booleanOption(raw.results, 'results', 'compare', errors)
  booleanOption(raw.batch, 'batch', 'compare', errors)
  const results = raw.results ?? true
  const batch = raw.batch ?? true
  const durableEvents = parseDurableEvents(raw, errors)
  const normalization = normalizationRules(raw.normalization, errors)
  let redaction = true
  if (typeof raw.redaction === 'boolean') redaction = raw.redaction
  else if (isPlainObject(raw.redaction)) {
    if (raw.redaction.enabled !== undefined && typeof raw.redaction.enabled !== 'boolean') errors.push('compare.redaction.enabled must be boolean')
    redaction = raw.redaction.enabled ?? true
  } else if (raw.redaction !== undefined) errors.push('compare.redaction must be boolean or an object')
  let maxDiffs
  if (raw.maxDiffs !== undefined) {
    if (!Number.isSafeInteger(raw.maxDiffs) || raw.maxDiffs < 1) errors.push('compare.maxDiffs must be a positive safe integer')
    else maxDiffs = raw.maxDiffs
  }
  if (!results && !batch && !durableEvents.enabled) errors.push('compare enables no comparison surface')
  return { results, batch, durableEvents, normalization, redaction, maxDiffs }
}

/** Validate one decoded scenario object and return its normalized form. */
export function validateScenario(raw, label = 'scenario') {
  const errors = []
  if (!isPlainObject(raw)) throw new ScenarioError(`${label}: scenario row must be an object`)
  assertNoUnknownKeys(raw, new Set(['schema', 'id', 'setup', 'batch', 'compare']), label, errors)
  if (raw.schema !== SCENARIO_SCHEMA) errors.push(`${label}.schema must be ${JSON.stringify(SCENARIO_SCHEMA)}`)
  if (typeof raw.id !== 'string' || raw.id.length === 0) errors.push(`${label}.id must be a nonempty string`)
  if (raw.setup !== undefined && !isPlainObject(raw.setup)) errors.push(`${label}.setup must be an object when present`)
  if (!isPlainObject(raw.batch)) {
    errors.push(`${label}.batch must be an object`)
  } else {
    assertNoUnknownKeys(raw.batch, new Set(['calls', 'maxParallelToolCalls', 'log', 'metadata']), `${label}.batch`, errors)
    if (raw.batch.maxParallelToolCalls !== undefined
      && (!Number.isSafeInteger(raw.batch.maxParallelToolCalls) || raw.batch.maxParallelToolCalls < 1)) {
      errors.push(`${label}.batch.maxParallelToolCalls must be a positive safe integer`)
    }
    if (raw.batch.log !== undefined) {
      if (!isPlainObject(raw.batch.log)) errors.push(`${label}.batch.log must be an object`)
      else {
        assertNoUnknownKeys(raw.batch.log, new Set(['turn', 'step']), `${label}.batch.log`, errors)
        for (const key of ['turn', 'step']) {
          if (!Number.isSafeInteger(raw.batch.log[key]) || raw.batch.log[key] < 1) errors.push(`${label}.batch.log.${key} must be a positive safe integer`)
        }
      }
    }
    if (!Array.isArray(raw.batch.calls) || raw.batch.calls.length === 0) {
      errors.push(`${label}.batch.calls must be a nonempty array`)
    } else {
      const ids = new Set()
      raw.batch.calls.forEach((call, index) => {
        const callLabel = `${label}.batch.calls[${index}]`
        if (!isPlainObject(call)) {
          errors.push(`${callLabel} must be an object`)
          return
        }
        assertNoUnknownKeys(call, new Set(['callId', 'name', 'arguments']), callLabel, errors)
        if (typeof call.callId !== 'string' || call.callId.length === 0) errors.push(`${callLabel}.callId must be a nonempty string`)
        else if (ids.has(call.callId)) errors.push(`${callLabel}.callId duplicates ${JSON.stringify(call.callId)}`)
        else ids.add(call.callId)
        if (typeof call.name !== 'string' || call.name.length === 0) errors.push(`${callLabel}.name must be a nonempty string`)
        if (typeof call.arguments !== 'string') errors.push(`${callLabel}.arguments must be a string (malformed JSON is allowed intentionally)`)
      })
    }
  }
  const compare = validateCompare(raw.compare, errors)
  if (errors.length > 0) throw new ScenarioError(`${label}: ${errors.join('; ')}`)
  return {
    schema: raw.schema,
    id: raw.id,
    setup: raw.setup ?? {},
    batch: raw.batch,
    compare,
  }
}

export function readScenarioFile(path) {
  const rows = readJsonlFile(path)
  if (rows.length === 0) throw new ScenarioError(`${path}: no scenario rows`)
  const scenarios = []
  const ids = new Set()
  for (const row of rows) {
    const scenario = validateScenario(row.value, `${path}:${row.line}`)
    if (ids.has(scenario.id)) throw new ScenarioError(`${path}:${row.line}: duplicate scenario id ${JSON.stringify(scenario.id)}`)
    ids.add(scenario.id)
    scenarios.push({ ...scenario, line: row.line, source: path })
  }
  return scenarios
}

export function selectScenario(scenarios, id, sourceLabel = 'scenario file') {
  if (id !== undefined) {
    const found = scenarios.find(scenario => scenario.id === id)
    if (!found) throw new ScenarioError(`${sourceLabel}: no scenario id ${JSON.stringify(id)}`)
    return found
  }
  if (scenarios.length !== 1) throw new ScenarioError(`${sourceLabel}: contains ${scenarios.length} scenarios; pass --scenario-id`)
  return scenarios[0]
}
