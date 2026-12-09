/** Exact structural JSON diff with deterministic output and JSON-path locations. */

import { formatJsonPath, isPlainObject, jsonPreview, jsonType } from './json-path.mjs'

const MISSING = Symbol('missing')

function diffEntry(pathSegments, kind, oracle, native) {
  return {
    path: formatJsonPath(pathSegments),
    kind,
    oraclePresent: oracle !== MISSING,
    nativePresent: native !== MISSING,
    oracleType: oracle === MISSING ? 'absent' : jsonType(oracle),
    nativeType: native === MISSING ? 'absent' : jsonType(native),
    oracle: oracle === MISSING ? '<absent>' : jsonPreview(oracle),
    native: native === MISSING ? '<absent>' : jsonPreview(native),
  }
}

function childSegment(key) {
  return typeof key === 'number' ? { kind: 'index', index: key } : { kind: 'key', key }
}

/**
 * Compare two JSON values. Object key order is intentionally insignificant;
 * array order is always significant. The return object separates the total
 * mismatch count from the stored prefix so reports can be bounded.
 */
export function diffJson(oracle, native, options = {}) {
  const maxDiffs = options.maxDiffs ?? 100
  const diffs = []
  let total = 0

  function record(pathSegments, kind, left, right) {
    total++
    if (diffs.length < maxDiffs) diffs.push(diffEntry(pathSegments, kind, left, right))
  }

  function walk(left, right, pathSegments) {
    if (left === MISSING || right === MISSING) {
      if (left !== right) record(pathSegments, 'missing', left, right)
      return
    }
    const leftType = jsonType(left)
    const rightType = jsonType(right)
    if (leftType !== rightType) {
      record(pathSegments, 'type', left, right)
      return
    }
    if (Array.isArray(left)) {
      if (left.length !== right.length) record(pathSegments, 'array-length', left.length, right.length)
      const common = Math.min(left.length, right.length)
      for (let index = 0; index < common; index++) {
        walk(left[index], right[index], [...pathSegments, childSegment(index)])
      }
      return
    }
    if (isPlainObject(left)) {
      const keys = new Set([...Object.keys(left), ...Object.keys(right)])
      for (const key of [...keys].sort()) {
        const hasLeft = Object.hasOwn(left, key)
        const hasRight = Object.hasOwn(right, key)
        const childPath = [...pathSegments, childSegment(key)]
        if (!hasLeft || !hasRight) {
          record(childPath, 'missing', hasLeft ? left[key] : MISSING, hasRight ? right[key] : MISSING)
        } else {
          walk(left[key], right[key], childPath)
        }
      }
      return
    }
    if (!Object.is(left, right)) record(pathSegments, 'value', left, right)
  }

  walk(oracle, native, [])
  return { diffs, total, truncated: total > diffs.length }
}

/** Deterministic multiset ordering used only when a scenario explicitly disables strict event order. */
export function canonicalOrderKey(value) {
  return jsonPreview(value, Number.POSITIVE_SAFE_INTEGER)
}
