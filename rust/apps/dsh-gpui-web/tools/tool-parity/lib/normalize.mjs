/**
 * Explicit, path-scoped normalization. Nothing is normalized merely because a
 * field looks like an id or timestamp; a scenario must name every path.
 */

import {
  deepCloneJson,
  parseJsonPath,
  replaceAtJsonPath,
  selectJsonPaths,
} from './json-path.mjs'

export class NormalizationError extends Error {
  constructor(message) {
    super(message)
    this.name = 'NormalizationError'
  }
}

const KIND_ALIASES = new Map([
  ['id', 'ids'],
  ['ids', 'ids'],
  ['job-id', 'job-ids'],
  ['job-ids', 'job-ids'],
  ['timestamp', 'timestamps'],
  ['timestamps', 'timestamps'],
  ['seq', 'seqs'],
  ['seqs', 'seqs'],
  ['regex', 'regex'],
  ['regexes', 'regex'],
  ['home-prefix', 'home-prefix'],
  ['home-prefixes', 'home-prefix'],
  ['workspace-prefix', 'workspace-prefix'],
  ['workspace-prefixes', 'workspace-prefix'],
])

export function canonicalNormalizationKind(kind, label = 'normalization rule') {
  const canonical = KIND_ALIASES.get(kind)
  if (!canonical) throw new NormalizationError(`${label} has unsupported kind ${JSON.stringify(kind)}`)
  return canonical
}

export function normalizeNormalizationRule(rule, index = 0) {
  const label = `normalization rule ${index + 1}`
  if (typeof rule !== 'object' || rule === null || Array.isArray(rule)) {
    throw new NormalizationError(`${label} must be an object`)
  }
  const kind = canonicalNormalizationKind(rule.kind, label)
  if (!Array.isArray(rule.paths) || rule.paths.length === 0) {
    throw new NormalizationError(`${label} must declare a nonempty paths array`)
  }
  const paths = rule.paths.map((path, pathIndex) => {
    if (typeof path !== 'string') throw new NormalizationError(`${label} path ${pathIndex + 1} must be a string`)
    return parseJsonPath(path, `${label} path ${JSON.stringify(path)}`)
  })
  const out = {
    kind,
    paths,
    pathStrings: rule.paths,
    replacement: rule.replacement,
    pattern: rule.pattern,
    oraclePrefix: rule.oraclePrefix ?? rule.oracle ?? rule.prefixes?.oracle,
    nativePrefix: rule.nativePrefix ?? rule.native ?? rule.prefixes?.native,
  }
  return out
}

function pad(number) {
  return String(number).padStart(4, '0')
}

function identityKey(value) {
  return `${typeof value}:${String(value)}`
}

function assertIdLike(value, side, path, kind) {
  if (typeof value !== 'string' && typeof value !== 'number') {
    throw new NormalizationError(`${side} ${path} configured as ${kind} must be a string or number, got ${Array.isArray(value) ? 'array' : value === null ? 'null' : typeof value}`)
  }
}

function applyIdentityRule(root, matches, side, rule) {
  const label = rule.kind === 'job-ids' ? 'job-id' : 'id'
  const replacements = new Map()
  let changed = 0
  for (const match of matches) {
    assertIdLike(match.value, side, match.path, rule.kind)
    const key = identityKey(match.value)
    if (!replacements.has(key)) replacements.set(key, `<${label}:${pad(replacements.size + 1)}>`)
    const replacement = replacements.get(key)
    const replaced = replaceAtJsonPath(root, match.segments, replacement)
    if (match.segments.length === 0) root = replaced
    changed++
  }
  return { root, changed, distinct: replacements.size }
}

function numericValue(value, side, path, kind) {
  if (typeof value !== 'number' || !Number.isFinite(value)) {
    throw new NormalizationError(`${side} ${path} configured as ${kind} must be a finite number`)
  }
  if (kind === 'seqs' && (!Number.isSafeInteger(value) || value < 0)) {
    throw new NormalizationError(`${side} ${path} configured as seqs must be a nonnegative safe integer`)
  }
  return value
}

function applyNumericRule(root, matches, side, rule) {
  const values = new Set()
  for (const match of matches) values.add(numericValue(match.value, side, match.path, rule.kind))
  const ordered = [...values].sort((a, b) => a - b)
  const ranks = new Map(ordered.map((value, index) => [value, index + 1]))
  const label = rule.kind === 'seqs' ? 'seq' : 'time'
  let changed = 0
  for (const match of matches) {
    const replacement = rule.replacement ?? `<${label}:${pad(ranks.get(match.value))}>`
    const replaced = replaceAtJsonPath(root, match.segments, replacement)
    if (match.segments.length === 0) root = replaced
    changed++
  }
  return { root, changed, distinct: ranks.size }
}

function escapeRegExp(text) {
  return text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')
}

function trimPrefix(prefix) {
  if (typeof prefix !== 'string' || prefix.length === 0) return ''
  if (prefix === '/' || /^[A-Za-z]:[\\/]$/.test(prefix)) return prefix
  return prefix.replace(/[\\/]+$/, '')
}

function replacePrefixOccurrences(text, prefix, replacement) {
  const trimmed = trimPrefix(prefix)
  if (trimmed === '' || trimmed === '/') return { text, count: 0 }
  // The lookahead prevents /home/work2 from matching a configured /home/work prefix.
  const pattern = new RegExp(`${escapeRegExp(trimmed)}(?=$|[^A-Za-z0-9._-])`, 'g')
  let count = 0
  const out = text.replace(pattern, () => {
    count++
    return replacement
  })
  return { text: out, count }
}

function applyRegexRule(root, matches, side, rule) {
  if (typeof rule.pattern !== 'string' || rule.pattern.length === 0) {
    throw new NormalizationError('regex normalization requires a nonempty pattern')
  }
  let pattern
  try {
    pattern = new RegExp(rule.pattern, 'g')
  } catch (error) {
    throw new NormalizationError(`regex normalization has invalid pattern: ${error instanceof Error ? error.message : String(error)}`)
  }
  const replacement = rule.replacement ?? '<regex>'
  let changed = 0
  for (const match of matches) {
    if (typeof match.value !== 'string') {
      throw new NormalizationError(`${side} ${match.path} configured as regex must be a string`)
    }
    const text = match.value.replace(pattern, () => {
      changed++
      return replacement
    })
    const replaced = replaceAtJsonPath(root, match.segments, text)
    if (match.segments.length === 0) root = replaced
  }
  return { root, changed }
}

function contextPrefix(context, kind) {
  return kind === 'home-prefix' ? context?.home : context?.workspace
}

function applyPrefixRule(root, matches, side, rule, context) {
  const explicit = side === 'oracle' ? rule.oraclePrefix : rule.nativePrefix
  const prefix = explicit ?? contextPrefix(context, rule.kind)
  const defaultReplacement = rule.kind === 'home-prefix' ? '<home>' : '<workspace>'
  const replacement = rule.replacement ?? defaultReplacement
  let matched = 0
  let replacements = 0
  for (const match of matches) {
    if (typeof match.value !== 'string') {
      throw new NormalizationError(`${side} ${match.path} configured as ${rule.kind} must be a string`)
    }
    matched++
    const replacedText = replacePrefixOccurrences(match.value, prefix, replacement)
    replacements += replacedText.count
    const replaced = replaceAtJsonPath(root, match.segments, replacedText.text)
    if (match.segments.length === 0) root = replaced
  }
  return { root, changed: replacements, matched, prefixConfigured: typeof prefix === 'string' && prefix.length > 0 }
}

/**
 * Normalize one oracle/native pair. Identity-like rules are relational within
 * each side: first occurrences map to <id:0001>, repetitions map to the same
 * placeholder, and numeric timestamp/seq values map to their ascending rank so
 * ordering relationships survive while absolute runtime values do not.
 */
export function normalizePair(oracleValue, nativeValue, rawRules, contexts = {}) {
  const roots = {
    oracle: deepCloneJson(oracleValue),
    native: deepCloneJson(nativeValue),
  }
  const stats = []
  const rules = rawRules.map((rule, index) => normalizeNormalizationRule(rule, index))
  rules.forEach((rule, ruleIndex) => {
    const stat = {
      index: ruleIndex,
      kind: rule.kind,
      paths: rule.pathStrings,
      matches: { oracle: 0, native: 0 },
      replacements: { oracle: 0, native: 0 },
    }
    for (const side of ['oracle', 'native']) {
      const matches = []
      for (const pattern of rule.paths) matches.push(...selectJsonPaths(roots[side], pattern))
      matches.sort((a, b) => a.order - b.order)
      stat.matches[side] = matches.length
      let applied
      if (rule.kind === 'ids' || rule.kind === 'job-ids') {
        applied = applyIdentityRule(roots[side], matches, side, rule)
      } else if (rule.kind === 'timestamps' || rule.kind === 'seqs') {
        applied = applyNumericRule(roots[side], matches, side, rule)
      } else if (rule.kind === 'regex') {
        applied = applyRegexRule(roots[side], matches, side, rule)
      } else {
        applied = applyPrefixRule(roots[side], matches, side, rule, contexts[side])
      }
      roots[side] = applied.root
      stat.replacements[side] = applied.changed
      if (applied.distinct !== undefined) stat[`${side}Distinct`] = applied.distinct
      if (applied.prefixConfigured === false) stat[`${side}PrefixConfigured`] = false
    }
    stats.push(stat)
  })
  return { oracle: roots.oracle, native: roots.native, stats }
}
