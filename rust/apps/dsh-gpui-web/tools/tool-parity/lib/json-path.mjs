/**
 * Small JSON-path subset used for explicit normalization configuration and
 * exact diff locations. Supported input syntax: `$`, `.key`, `["key"]`,
 * `[0]`, and `[*]`. There are intentionally no filters, recursive descent,
 * or script expressions.
 */

export class JsonPathError extends Error {
  constructor(message) {
    super(message)
    this.name = 'JsonPathError'
  }
}

const SAFE_KEY = /^[A-Za-z_$][A-Za-z0-9_$]*$/

export function isPlainObject(value) {
  return typeof value === 'object' && value !== null && !Array.isArray(value)
}

function parseBareKey(source, start) {
  let index = start
  while (index < source.length && source[index] !== '.' && source[index] !== '[') index++
  if (index === start) throw new JsonPathError(`empty property name in JSON path at character ${start}`)
  return { key: source.slice(start, index), index }
}

function parseDoubleQuoted(source, start) {
  let index = start + 1
  let escaped = false
  while (index < source.length) {
    const ch = source[index]
    if (escaped) escaped = false
    else if (ch === '\\') escaped = true
    else if (ch === '"') {
      const raw = source.slice(start, index + 1)
      try {
        return { key: JSON.parse(raw), index: index + 1 }
      } catch {
        throw new JsonPathError(`invalid quoted property in JSON path at character ${start}`)
      }
    }
    index++
  }
  throw new JsonPathError(`unterminated quoted property in JSON path at character ${start}`)
}

/** Parse the supported JSON-path subset into typed segments. */
export function parseJsonPath(source, label = 'JSON path') {
  if (typeof source !== 'string' || source.length === 0) {
    throw new JsonPathError(`${label} must be a nonempty string`)
  }
  if (source[0] !== '$') throw new JsonPathError(`${label} must start with $`)
  const segments = []
  let index = 1
  while (index < source.length) {
    if (source[index] === '.') {
      const parsed = parseBareKey(source, index + 1)
      segments.push({ kind: 'key', key: parsed.key })
      index = parsed.index
      continue
    }
    if (source[index] !== '[') {
      throw new JsonPathError(`unexpected character ${JSON.stringify(source[index])} in ${label} at character ${index}`)
    }
    index++
    if (source[index] === '*') {
      index++
      if (source[index] !== ']') throw new JsonPathError(`wildcard must end with ] in ${label} at character ${index}`)
      segments.push({ kind: 'wildcard' })
      index++
      continue
    }
    if (source[index] === '"') {
      const parsed = parseDoubleQuoted(source, index)
      index = parsed.index
      if (source[index] !== ']') throw new JsonPathError(`quoted property must end with ] in ${label} at character ${index}`)
      segments.push({ kind: 'key', key: parsed.key })
      index++
      continue
    }
    const digitsStart = index
    while (index < source.length && /[0-9]/.test(source[index])) index++
    if (digitsStart !== index && source[index] === ']') {
      const raw = source.slice(digitsStart, index)
      if (!/^(0|[1-9][0-9]*)$/.test(raw)) throw new JsonPathError(`invalid array index in ${label} at character ${digitsStart}`)
      const number = Number(raw)
      if (!Number.isSafeInteger(number)) throw new JsonPathError(`array index is not a safe integer in ${label}`)
      segments.push({ kind: 'index', index: number })
      index++
      continue
    }
    throw new JsonPathError(`unsupported bracket segment in ${label} at character ${digitsStart}`)
  }
  return segments
}

function quoteKey(key) {
  return JSON.stringify(key)
}

/** Render concrete or pattern segments in the canonical exact-path form. */
export function formatJsonPath(segments) {
  let out = '$'
  for (const segment of segments) {
    if (segment.kind === 'key') {
      out += SAFE_KEY.test(segment.key) ? `.${segment.key}` : `[${quoteKey(segment.key)}]`
    } else if (segment.kind === 'index') {
      out += `[${segment.index}]`
    } else if (segment.kind === 'wildcard') {
      out += '[*]'
    } else {
      throw new JsonPathError(`unknown path segment kind ${String(segment.kind)}`)
    }
  }
  return out
}

export function appendPathSegment(segments, segment) {
  return [...segments, segment]
}

function wildcardChildren(value) {
  if (Array.isArray(value)) return value.map((_, index) => ({ segment: { kind: 'index', index }, value: value[index] }))
  if (isPlainObject(value)) return Object.keys(value).sort().map(key => ({ segment: { kind: 'key', key }, value: value[key] }))
  return []
}

/**
 * Select concrete matches for one parsed pattern. Missing branches are not an
 * error: explicit normalization applies only where the optional field exists.
 * Object wildcards use ordinary JavaScript own-key order; array order is exact.
 */
export function selectJsonPaths(root, patternSegments) {
  const matches = []
  let order = 0
  function walk(value, patternIndex, concreteSegments) {
    if (patternIndex === patternSegments.length) {
      matches.push({
        segments: concreteSegments,
        path: formatJsonPath(concreteSegments),
        value,
        order: order++,
      })
      return
    }
    const segment = patternSegments[patternIndex]
    if (segment.kind === 'wildcard') {
      for (const child of wildcardChildren(value)) {
        walk(child.value, patternIndex + 1, appendPathSegment(concreteSegments, child.segment))
      }
      return
    }
    if (segment.kind === 'key') {
      if (isPlainObject(value) && Object.hasOwn(value, segment.key)) {
        walk(value[segment.key], patternIndex + 1, appendPathSegment(concreteSegments, segment))
      }
      return
    }
    if (segment.kind === 'index') {
      if (Array.isArray(value) && segment.index < value.length) {
        walk(value[segment.index], patternIndex + 1, appendPathSegment(concreteSegments, segment))
      }
    }
  }
  walk(root, 0, [])
  return matches
}

/** Replace a value at a concrete path previously returned by selectJsonPaths. */
export function replaceAtJsonPath(root, segments, replacement) {
  if (segments.length === 0) return replacement
  let parent = root
  for (let index = 0; index < segments.length - 1; index++) {
    const segment = segments[index]
    parent = segment.kind === 'key' ? parent?.[segment.key] : parent?.[segment.index]
    if (parent === undefined || parent === null) throw new JsonPathError(`cannot replace missing path ${formatJsonPath(segments)}`)
  }
  const last = segments[segments.length - 1]
  if (last.kind === 'key') parent[last.key] = replacement
  else if (last.kind === 'index') parent[last.index] = replacement
  else throw new JsonPathError('cannot replace through a wildcard segment')
  return root
}

export function deepCloneJson(value) {
  return value === undefined ? undefined : JSON.parse(JSON.stringify(value))
}

/** Convert JSON into a key-sorted representation for deterministic hashing/multiset comparison. */
export function stableJsonValue(value) {
  if (Array.isArray(value)) return value.map(stableJsonValue)
  if (isPlainObject(value)) {
    const out = {}
    for (const key of Object.keys(value).sort()) out[key] = stableJsonValue(value[key])
    return out
  }
  return value
}

export function stableJsonStringify(value) {
  return JSON.stringify(stableJsonValue(value))
}

export function jsonType(value) {
  if (value === null) return 'null'
  if (Array.isArray(value)) return 'array'
  return typeof value
}

export function jsonPreview(value, limit = 240) {
  let text
  try {
    text = stableJsonStringify(value)
  } catch {
    text = String(value)
  }
  if (text === undefined) return '<absent>'
  return text.length > limit ? `${text.slice(0, limit)}…(${text.length - limit} more chars)` : text
}
