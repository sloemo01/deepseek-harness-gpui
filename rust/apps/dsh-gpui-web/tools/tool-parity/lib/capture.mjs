/** Canonical capture JSONL contract and readers used by oracle/native adapters. */

import { dirname, isAbsolute, join } from 'node:path'

import { isPlainObject } from './json-path.mjs'
import { readJsonlFile, writeJsonl } from './jsonl.mjs'

export const CAPTURE_SCHEMA = 'dsh.tool-parity.capture/v1'
export const RESULT_SCHEMA = 'dsh.tool-parity.result/v1'
export const BATCH_SCHEMA = 'dsh.tool-parity.batch/v1'
export const SESSION_HEADER_SCHEMA = 'dsh.tool-parity.session-header/v1'
export const SESSION_EVENT_SCHEMA = 'dsh.tool-parity.session-event/v1'

export class CaptureError extends Error {
  constructor(message) {
    super(message)
    this.name = 'CaptureError'
  }
}

function fail(file, line, message) {
  throw new CaptureError(`${file}:${line}: ${message}`)
}

function objectKeys(value) {
  return isPlainObject(value) ? Object.keys(value) : []
}

/** Convert the scenario's fixed raw calls to the oracle ToolBatchInput shape. */
export function oracleBatchInputFromScenario(scenario) {
  const input = {
    calls: scenario.batch.calls.map(call => ({
      id: call.callId,
      name: call.name,
      arguments: call.arguments,
    })),
  }
  if (scenario.batch.maxParallelToolCalls !== undefined) input.maxParallelToolCalls = scenario.batch.maxParallelToolCalls
  if (scenario.batch.log !== undefined) input.log = { ...scenario.batch.log }
  return input
}

/**
 * Serialize canonical per-call rows. `result` objects are not projection- or
 * presentation-filtered: value/error/content/meta/additionalContexts/
 * concludesTurn survive exactly as JSON data returned by the runtime adapter.
 */
export function resultRowsFromBatch(batchResult) {
  if (!isPlainObject(batchResult) || !Array.isArray(batchResult.results)) {
    throw new CaptureError('batch result must contain a results array')
  }
  return batchResult.results.map((entry, index) => {
    if (!isPlainObject(entry) || typeof entry.callId !== 'string' || !isPlainObject(entry.result)) {
      throw new CaptureError(`batch result ${index} must contain callId and result`)
    }
    return { schema: RESULT_SCHEMA, callId: entry.callId, result: entry.result }
  })
}

export function batchSummaryRow(batchResult) {
  return {
    schema: BATCH_SCHEMA,
    additionalContexts: batchResult.additionalContexts ?? [],
    concluded: batchResult.concluded === true,
  }
}

export function captureHeaderRow(runtime, metadata = {}) {
  return { schema: CAPTURE_SCHEMA, runtime, ...metadata }
}

export function serializeCapture({ runtime, batchResult, metadata = {} }) {
  return writeJsonl([
    captureHeaderRow(runtime, metadata),
    ...resultRowsFromBatch(batchResult),
    batchSummaryRow(batchResult),
  ])
}

function validateCanonicalResult(result, file, line) {
  const label = `${file}:${line}`
  const keys = new Set(objectKeys(result))
  const allowed = new Set(['isError', 'value', 'error', 'content', 'meta', 'additionalContexts', 'concludesTurn'])
  for (const key of keys) if (!allowed.has(key)) fail(file, line, `canonical result has unknown key ${JSON.stringify(key)}`)
  if (typeof result.isError !== 'boolean') fail(file, line, 'canonical result.isError must be boolean')
  if (!Array.isArray(result.content)) fail(file, line, 'canonical result.content must be an array')
  result.content.forEach((block, index) => {
    if (!isPlainObject(block) || typeof block.type !== 'string') {
      fail(file, line, `canonical result.content[${index}] must be an object with a string type`)
    }
  })
  if (result.error !== undefined) {
    if (!isPlainObject(result.error)) fail(file, line, 'canonical result.error must be an object')
    for (const key of Object.keys(result.error)) {
      if (key !== 'message' && key !== 'info') fail(file, line, `canonical result.error has unknown key ${JSON.stringify(key)}`)
    }
  }
  if (result.isError) {
    if (!isPlainObject(result.error) || typeof result.error.message !== 'string') {
      fail(file, line, 'canonical error result requires error.message')
    }
    if (Object.hasOwn(result, 'value')) fail(file, line, 'canonical error result must omit value')
    if (Object.hasOwn(result, 'concludesTurn')) fail(file, line, 'canonical error result must omit concludesTurn')
  } else {
    if (Object.hasOwn(result, 'error')) fail(file, line, 'canonical success result must omit error')
    if (result.concludesTurn !== undefined && result.concludesTurn !== true) {
      fail(file, line, 'canonical success result.concludesTurn may only be true when present')
    }
  }
  if (result.additionalContexts !== undefined && !Array.isArray(result.additionalContexts)) {
    fail(file, line, 'canonical result.additionalContexts must be an array when present')
  }
}

/** Read one canonical capture JSONL file in the adapter contract format. */
export function readCaptureFile(path) {
  const rows = readJsonlFile(path)
  const metadata = {}
  const results = []
  let batch = null
  const seen = new Set()
  for (const row of rows) {
    const value = row.value
    if (!isPlainObject(value) || typeof value.schema !== 'string') fail(path, row.line, 'capture row must be an object with a schema string')
    if (value.schema === CAPTURE_SCHEMA) {
      if (Object.keys(metadata).length > 0) fail(path, row.line, 'duplicate capture metadata row')
      for (const key of Object.keys(value)) {
        if (key !== 'schema') metadata[key] = value[key]
      }
      continue
    }
    if (value.schema === RESULT_SCHEMA) {
      if (typeof value.callId !== 'string' || value.callId.length === 0) fail(path, row.line, 'result row requires nonempty callId')
      if (seen.has(value.callId)) fail(path, row.line, `duplicate result callId ${JSON.stringify(value.callId)}`)
      if (!isPlainObject(value.result)) fail(path, row.line, 'result row requires canonical result object')
      validateCanonicalResult(value.result, path, row.line)
      seen.add(value.callId)
      results.push({ callId: value.callId, result: value.result, line: row.line })
      continue
    }
    if (value.schema === BATCH_SCHEMA) {
      if (batch !== null) fail(path, row.line, 'duplicate batch summary row')
      if (!Array.isArray(value.additionalContexts)) fail(path, row.line, 'batch row.additionalContexts must be an array')
      if (typeof value.concluded !== 'boolean') fail(path, row.line, 'batch row.concluded must be boolean')
      batch = { additionalContexts: value.additionalContexts, concluded: value.concluded, line: row.line }
      continue
    }
    fail(path, row.line, `unknown capture row schema ${JSON.stringify(value.schema)}`)
  }
  return { sourcePath: path, metadata, results, batch }
}

/** Report scenario-input violations without printing capture payloads. */
export function validateCaptureAgainstScenario(capture, scenario, side) {
  const errors = []
  const expected = scenario.batch.calls.map(call => call.callId)
  const actual = capture.results.map(row => row.callId)
  const expectedSet = new Set(expected)
  const actualSet = new Set(actual)
  for (const callId of expected) {
    if (!actualSet.has(callId)) errors.push(`${side}: missing result for fixed callId ${JSON.stringify(callId)}`)
  }
  for (const callId of actual) {
    if (!expectedSet.has(callId)) errors.push(`${side}: unexpected result for callId ${JSON.stringify(callId)}`)
  }
  const commonLength = Math.min(expected.length, actual.length)
  for (let index = 0; index < commonLength; index++) {
    if (expected[index] === actual[index]) continue
    errors.push(`${side}: result order differs at index ${index}: expected fixed callId ${JSON.stringify(expected[index])}, got ${JSON.stringify(actual[index])}`)
  }
  if (actual.length !== expected.length) {
    errors.push(`${side}: result count ${actual.length} does not match fixed batch call count ${expected.length}`)
  }
  return errors
}

export function serializeSessionEventRows(events, headerMetadata = undefined) {
  const rows = []
  if (headerMetadata !== undefined) rows.push({ schema: SESSION_HEADER_SCHEMA, ...headerMetadata })
  rows.push(...events.map(event => ({ schema: SESSION_EVENT_SCHEMA, event })))
  return writeJsonl(rows)
}

/** Read pre-extracted durable event JSONL; both wrapped rows and bare event rows are accepted. */
export function readEventsFile(path) {
  const rows = readJsonlFile(path)
  const events = []
  let header = null
  for (const row of rows) {
    const value = row.value
    if (!isPlainObject(value)) fail(path, row.line, 'event row must be an object')
    if (value.schema === SESSION_HEADER_SCHEMA) {
      header = value
      continue
    }
    const event = value.schema === SESSION_EVENT_SCHEMA ? value.event : value
    if (!isPlainObject(event) || typeof event.type !== 'string') fail(path, row.line, 'event row requires an event object with type')
    events.push(event)
  }
  return { sourcePath: path, header, events }
}

export function eventToolCallId(event) {
  if (!isPlainObject(event) || !isPlainObject(event.data)) return undefined
  if (event.type === 'tool/call') return typeof event.data.callId === 'string' ? event.data.callId : undefined
  if (event.type !== 'tool/result') return undefined
  const message = isPlainObject(event.data.message) ? event.data.message : {}
  if (typeof message.toolCallId === 'string') return message.toolCallId
  if (isPlainObject(message.source) && typeof message.source.callId === 'string') return message.source.callId
  if (Array.isArray(message.content)) {
    for (const block of message.content) {
      if (isPlainObject(block) && typeof block.toolCallId === 'string') return block.toolCallId
    }
  }
  return undefined
}

/** Apply scenario event-type and fixed-call selection to decoded durable rows. */
export function filterEventsForScenario(events, scenario) {
  const durable = scenario.compare.durableEvents
  const types = new Set(durable.types)
  const callIds = new Set(scenario.batch.calls.map(call => call.callId))
  return events.filter(event => {
    if (!isPlainObject(event) || !types.has(event.type)) return false
    if (!durable.onlyScenarioCallIds) return true
    if (event.type !== 'tool/call' && event.type !== 'tool/result') return true
    const callId = eventToolCallId(event)
    return callId !== undefined && callIds.has(callId)
  })
}

export function resolveArtifactPath(path, baseFile) {
  if (typeof path !== 'string' || path.length === 0) return undefined
  return isAbsolute(path) ? path : join(dirname(baseFile), path)
}
