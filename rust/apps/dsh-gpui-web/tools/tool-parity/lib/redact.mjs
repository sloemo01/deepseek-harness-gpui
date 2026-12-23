/**
 * Security-first redaction applied before comparison and reporting. The
 * comparator intentionally treats redacted secret values as non-parity data:
 * a difference inside a credential must never be needed to print a useful diff.
 */

import { isPlainObject } from './json-path.mjs'

export const REDACTED = '<redacted>'
export const REDACTED_URL_VALUE = 'REDACTED'

const EXACT_SENSITIVE_KEYS = new Set([
  'authorization',
  'proxyauthorization',
  'cookie',
  'cookies',
  'setcookie',
  'apikey',
  'xapikey',
  'token',
  'secret',
  'password',
  'passphrase',
  'credential',
  'credentials',
  'bearer',
  'code',
  'sig',
  'signature',
])

function compactKey(key) {
  return String(key).toLowerCase().replace(/[^a-z0-9]/g, '')
}

/** Conservative key classifier for auth, cookie, token, and api-key-shaped fields. */
export function isSensitiveFieldKey(key) {
  const compact = compactKey(key)
  if (compact.length === 0) return false
  if (EXACT_SENSITIVE_KEYS.has(compact)) return true
  if (compact.includes('authorization')) return true
  if (compact.endsWith('apikey') || compact.endsWith('accesskey') || compact.endsWith('secretkey') || compact.endsWith('privatekey')) return true
  if (compact.endsWith('accesstoken') || compact.endsWith('refreshtoken') || compact.endsWith('idtoken')) return true
  if (compact.endsWith('sessiontoken') || compact.endsWith('csrftoken') || compact.endsWith('xsrftoken') || compact.endsWith('authtoken')) return true
  if (compact.length > 'token'.length && compact.endsWith('token')) return true
  if (compact.length > 'secret'.length && compact.endsWith('secret')) return true
  if (compact.length > 'password'.length && compact.endsWith('password')) return true
  if (compact.length > 'cookie'.length && compact.endsWith('cookie')) return true
  return false
}

function sensitiveQueryKey(rawKey) {
  let key = rawKey
  try {
    key = decodeURIComponent(rawKey.replace(/\+/g, ' '))
  } catch {
    // Keep the encoded spelling; compacting still catches ordinary key names.
  }
  return isSensitiveFieldKey(key) || compactKey(key) === "code"
}

function splitUrlTrailingPunctuation(candidate) {
  let end = candidate.length
  while (end > 0 && /[.,;:!?)\]}]/.test(candidate[end - 1])) end--
  return [candidate.slice(0, end), candidate.slice(end)]
}

function redactUserInfo(url) {
  // https://user:password@example/... — keep the username shape but remove the password.
  return url.replace(/^(https?:\/\/[^/\s:@]+:)([^@/\s]+)(@)/i, '$1REDACTED$3')
}

function redactUrlQuery(url) {
  const hashAt = url.indexOf('#')
  const beforeHash = hashAt === -1 ? url : url.slice(0, hashAt)
  const hash = hashAt === -1 ? '' : url.slice(hashAt)
  const queryAt = beforeHash.indexOf('?')
  if (queryAt === -1) return { url, changed: false }
  const prefix = beforeHash.slice(0, queryAt + 1)
  const query = beforeHash.slice(queryAt + 1)
  let changed = false
  const parts = query.split('&').map(part => {
    if (part === '') return part
    const equalAt = part.indexOf('=')
    const rawKey = equalAt === -1 ? part : part.slice(0, equalAt)
    if (!sensitiveQueryKey(rawKey)) return part
    changed = true
    return `${rawKey}=${REDACTED_URL_VALUE}`
  })
  return { url: prefix + parts.join('&') + hash, changed }
}

const URL_CANDIDATE = /https?:\/\/[^\s"'<>]+/gi
const BEARER_TOKEN = /\bBearer[ \t]+[A-Za-z0-9._~+\/-]+={0,2}/gi
const AUTH_ASSIGNMENT = /\b(authorization|proxy-authorization|cookie|set-cookie|api[-_]?key|x-api[-_]?key)(\s*)([:=])(\s*)(Bearer[ \t]+)?[^\s,;\n]+/gi

/** Redact credentials embedded in one free-form string. */
export function redactString(input) {
  if (typeof input !== 'string' || input.length === 0) return { value: input, count: 0 }
  let count = 0
  let value = input.replace(URL_CANDIDATE, candidate => {
    const [rawUrl, trailing] = splitUrlTrailingPunctuation(candidate)
    let url = redactUserInfo(rawUrl)
    const userInfoChanged = url !== rawUrl
    const queryResult = redactUrlQuery(url)
    url = queryResult.url
    if (userInfoChanged || queryResult.changed) count++
    return url + trailing
  })
  value = value.replace(AUTH_ASSIGNMENT, (_match, key, spaceBefore, separator, spaceAfter, bearer = '') => {
    count++
    return `${key}${spaceBefore}${separator}${spaceAfter}${bearer}${REDACTED_URL_VALUE}`
  })
  value = value.replace(BEARER_TOKEN, match => {
    count++
    return `${match.slice(0, match.indexOf(' ') + 1)}${REDACTED_URL_VALUE}`
  })
  return { value, count }
}

/**
 * Deep-redact one JSON value. Sensitive object keys replace the complete
 * value, including nested objects. Strings are scanned for credentialed URLs,
 * authorization/cookie assignments, and bearer tokens.
 */
export function redactJson(value) {
  let count = 0
  function walk(node, key) {
    if (key !== undefined && isSensitiveFieldKey(key)) {
      count++
      return REDACTED
    }
    if (typeof node === 'string') {
      const redacted = redactString(node)
      count += redacted.count
      return redacted.value
    }
    if (Array.isArray(node)) return node.map(item => walk(item, undefined))
    if (isPlainObject(node)) {
      const out = {}
      for (const childKey of Object.keys(node)) out[childKey] = walk(node[childKey], childKey)
      return out
    }
    return node
  }
  return { value: walk(value, undefined), count }
}
