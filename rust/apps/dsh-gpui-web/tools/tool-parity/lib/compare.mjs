/** Oracle/native comparison pipeline: redact, explicitly normalize, then exact diff. */

import { filterEventsForScenario, validateCaptureAgainstScenario } from './capture.mjs'
import { diffJson } from './diff.mjs'
import { stableJsonStringify } from './json-path.mjs'
import { normalizePair } from './normalize.mjs'
import { redactJson } from './redact.mjs'

function projectionFor(capture, events, scenario) {
  const projection = {}
  if (scenario.compare.results) {
    projection.results = capture.results.map(row => ({ callId: row.callId, result: row.result }))
  }
  if (scenario.compare.batch) {
    projection.batch = capture.batch === null
      ? null
      : { additionalContexts: capture.batch.additionalContexts, concluded: capture.batch.concluded }
  }
  if (scenario.compare.durableEvents.enabled) {
    projection.durableEvents = filterEventsForScenario(events ?? [], scenario)
  }
  return projection
}

function sortDurableEvents(projection) {
  if (!Array.isArray(projection.durableEvents)) return
  projection.durableEvents = [...projection.durableEvents].sort((a, b) => {
    const left = stableJsonStringify(a)
    const right = stableJsonStringify(b)
    return left < right ? -1 : left > right ? 1 : 0
  })
}

/**
 * Compare one scenario. `events` values are decoded durable event arrays; pass
 * null rather than [] when the artifact itself is absent so the report can
 * distinguish missing harness evidence from an empty event selection.
 */
export function compareCaptures({
  scenario,
  oracleCapture,
  nativeCapture,
  oracleEvents = null,
  nativeEvents = null,
  redaction = true,
  maxDiffs = undefined,
  artifacts = {},
}) {
  const inputErrors = [
    ...validateCaptureAgainstScenario(oracleCapture, scenario, 'oracle'),
    ...validateCaptureAgainstScenario(nativeCapture, scenario, 'native'),
  ]
  if (scenario.compare.durableEvents.enabled) {
    if (oracleEvents === null) inputErrors.push('oracle: durable comparison enabled but no session log or event JSONL was supplied')
    if (nativeEvents === null) inputErrors.push('native: durable comparison enabled but no session log or event JSONL was supplied')
  }

  const rawOracle = projectionFor(oracleCapture, oracleEvents, scenario)
  const rawNative = projectionFor(nativeCapture, nativeEvents, scenario)
  const redactionEnabled = redaction && scenario.compare.redaction !== false
  let redactedOracle = rawOracle
  let redactedNative = rawNative
  let redactionCount = 0
  if (redactionEnabled) {
    const left = redactJson(rawOracle)
    const right = redactJson(rawNative)
    redactedOracle = left.value
    redactedNative = right.value
    redactionCount = left.count + right.count
  }

  let normalized
  const normalizationErrors = []
  try {
    normalized = normalizePair(redactedOracle, redactedNative, scenario.compare.normalization, {
      oracle: oracleCapture.metadata,
      native: nativeCapture.metadata,
    })
  } catch (error) {
    normalizationErrors.push(error instanceof Error ? error.message : String(error))
    normalized = { oracle: redactedOracle, native: redactedNative, stats: [] }
  }

  if (!scenario.compare.durableEvents.strictOrder) {
    sortDurableEvents(normalized.oracle)
    sortDurableEvents(normalized.native)
  }

  const limit = maxDiffs ?? scenario.compare.maxDiffs ?? 100
  const diff = diffJson(normalized.oracle, normalized.native, { maxDiffs: limit })
  const allInputErrors = [...inputErrors, ...normalizationErrors]
  return {
    schema: 'dsh.tool-parity.report/v1',
    scenarioId: scenario.id,
    status: diff.total === 0 && allInputErrors.length === 0 ? 'pass' : 'fail',
    diffCount: diff.total,
    diffs: diff.diffs,
    truncated: diff.truncated,
    inputErrors: allInputErrors,
    redaction: {
      enabled: redactionEnabled,
      redactedValues: redactionCount,
    },
    normalization: {
      ruleCount: scenario.compare.normalization.length,
      strictEventOrder: scenario.compare.durableEvents.strictOrder,
      stats: normalized.stats,
    },
    surfaces: {
      results: scenario.compare.results,
      batch: scenario.compare.batch,
      durableEvents: scenario.compare.durableEvents.enabled,
      durableEventTypes: scenario.compare.durableEvents.types,
    },
    artifacts,
  }
}
