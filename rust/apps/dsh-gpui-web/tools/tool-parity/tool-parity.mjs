#!/usr/bin/env node
/** CLI for the dependency-light goal-10.4 tool-parity comparator. */

import { writeFileSync } from 'node:fs'
import { basename } from 'node:path'
import { fileURLToPath } from 'node:url'

import { compareCaptures } from './lib/compare.mjs'
import {
  readCaptureFile,
  readEventsFile,
  resolveArtifactPath,
  serializeSessionEventRows,
} from './lib/capture.mjs'
import { readScenarioFile, selectScenario } from './lib/scenario.mjs'
import { readSessionLogFile } from './lib/session-log.mjs'

const USAGE = `Usage:
  node tool-parity.mjs compare --scenario <scenario.jsonl> [--scenario-id <id>]
    --oracle <oracle-results.jsonl> --native <native-results.jsonl>
    [--oracle-session <session.vN.jsonl[.zstd]>] [--native-session <session.vN.jsonl[.zstd]>]
    [--oracle-events <events.jsonl>] [--native-events <events.jsonl>]
    [--format text|json] [--output <report.json>] [--max-diffs <n>] [--no-redact]

  node tool-parity.mjs extract-session <session.vN.jsonl[.zstd]> [--output <events.jsonl>] [--recover-torn]

  node tool-parity.mjs validate-scenarios <scenario.jsonl> [...]

Notes:
  Result capture metadata may carry a relative or absolute "session" path; explicit
  --*-session overrides it, and explicit --*-events overrides session extraction.
  Exit status is 0 for pass, 1 for parity/input validation failure, and 2 for usage or unreadable input.
`

class UsageError extends Error {}

function parseArgs(argv) {
  const options = { _: [] }
  const booleanFlags = new Set(['json', 'no-redact', 'recover-torn', 'help'])
  for (let index = 0; index < argv.length; index++) {
    const arg = argv[index]
    if (!arg.startsWith('--')) {
      options._.push(arg)
      continue
    }
    const equalAt = arg.indexOf('=')
    const key = arg.slice(2, equalAt === -1 ? undefined : equalAt)
    if (booleanFlags.has(key)) {
      if (equalAt !== -1) throw new UsageError(`--${key} does not take a value`)
      options[key] = true
      continue
    }
    const value = equalAt === -1 ? argv[++index] : arg.slice(equalAt + 1)
    if (value === undefined || value.startsWith('--')) throw new UsageError(`--${key} requires a value`)
    options[key] = value
  }
  return options
}

function requireOption(options, key) {
  if (typeof options[key] !== 'string' || options[key].length === 0) throw new UsageError(`missing required --${key}`)
  return options[key]
}

async function eventInput(side, capture, options) {
  const explicitEvents = options[`${side}-events`]
  if (explicitEvents !== undefined) {
    const parsed = readEventsFile(explicitEvents)
    return {
      events: parsed.events,
      artifactPath: explicitEvents,
      artifactKind: 'event-jsonl',
      warnings: [],
    }
  }
  const explicitSession = options[`${side}-session`]
  const metadataSession = resolveArtifactPath(capture.metadata.session, capture.sourcePath)
  const sessionPath = explicitSession ?? metadataSession
  if (sessionPath === undefined) return null
  const decoded = await readSessionLogFile(sessionPath, { recoverTorn: options['recover-torn'] === true })
  return {
    events: decoded.events,
    artifactPath: sessionPath,
    artifactKind: 'session-log',
    sessionMetadata: decoded.metadata,
    warnings: decoded.warnings,
  }
}

function printableReport(report) {
  const lines = []
  lines.push(`tool-parity status=${report.status} scenario=${report.scenarioId}`)
  lines.push(`surfaces results=${report.surfaces.results} batch=${report.surfaces.batch} durableEvents=${report.surfaces.durableEvents}`)
  lines.push(`redaction enabled=${report.redaction.enabled} redactedValues=${report.redaction.redactedValues}`)
  lines.push(`normalization rules=${report.normalization.ruleCount} strictEventOrder=${report.normalization.strictEventOrder}`)
  if (report.inputErrors.length > 0) {
    lines.push(`inputErrors ${report.inputErrors.length}`)
    for (const error of report.inputErrors) lines.push(`  ${error}`)
  }
  lines.push(`diffs ${report.diffCount}${report.truncated ? ` (showing ${report.diffs.length})` : ''}`)
  for (const diff of report.diffs) {
    lines.push(`  ${diff.path} [${diff.kind}] oracle=${diff.oracle} native=${diff.native}`)
  }
  return lines.join('\n') + '\n'
}

async function compareCommand(options) {
  const scenarioPath = requireOption(options, 'scenario')
  const oraclePath = requireOption(options, 'oracle')
  const nativePath = requireOption(options, 'native')
  const scenarios = readScenarioFile(scenarioPath)
  const scenario = selectScenario(scenarios, options['scenario-id'], scenarioPath)
  const oracleCapture = readCaptureFile(oraclePath)
  const nativeCapture = readCaptureFile(nativePath)
  const oracleInput = await eventInput('oracle', oracleCapture, options)
  const nativeInput = await eventInput('native', nativeCapture, options)
  let maxDiffs
  if (options['max-diffs'] !== undefined) {
    maxDiffs = Number(options['max-diffs'])
    if (!Number.isSafeInteger(maxDiffs) || maxDiffs < 1) throw new UsageError('--max-diffs must be a positive integer')
  }
  const artifacts = {
    scenario: scenarioPath,
    oracleResults: oraclePath,
    nativeResults: nativePath,
    ...(oracleInput ? { oracleEvents: oracleInput.artifactPath, oracleEventKind: oracleInput.artifactKind } : {}),
    ...(nativeInput ? { nativeEvents: nativeInput.artifactPath, nativeEventKind: nativeInput.artifactKind } : {}),
  }
  const report = compareCaptures({
    scenario,
    oracleCapture,
    nativeCapture,
    oracleEvents: oracleInput?.events ?? null,
    nativeEvents: nativeInput?.events ?? null,
    redaction: options['no-redact'] !== true,
    maxDiffs,
    artifacts,
  })
  for (const warning of [...(oracleInput?.warnings ?? []), ...(nativeInput?.warnings ?? [])]) {
    report.inputErrors.push(`session warning: ${warning}`)
    if (report.status === 'pass') report.status = 'fail'
  }
  const json = `${JSON.stringify(report, null, 2)}\n`
  if (options.output !== undefined) writeFileSync(options.output, json)
  if ((options.format ?? 'text') === 'json' || options.json === true) process.stdout.write(json)
  else if ((options.format ?? 'text') === 'text') process.stdout.write(printableReport(report))
  else throw new UsageError(`unsupported --format ${JSON.stringify(options.format)}`)
  return report.status === 'pass' ? 0 : 1
}

async function extractSessionCommand(options, positional) {
  const input = positional[0] ?? options.input
  if (input === undefined) throw new UsageError('extract-session requires a session log path')
  const decoded = await readSessionLogFile(input, { recoverTorn: options['recover-torn'] === true })
  const rows = serializeSessionEventRows(decoded.events, {
    header: decoded.header,
    source: input,
    metadata: decoded.metadata,
    warnings: decoded.warnings,
  })
  if (options.output !== undefined) writeFileSync(options.output, rows)
  else process.stdout.write(rows)
  return 0
}

function validateScenariosCommand(_options, positional) {
  if (positional.length === 0) throw new UsageError('validate-scenarios requires at least one scenario JSONL file')
  let count = 0
  for (const path of positional) {
    const scenarios = readScenarioFile(path)
    count += scenarios.length
    process.stdout.write(`${path}: ${scenarios.length} scenario(s) valid\n`)
  }
  return count === 0 ? 1 : 0
}

async function main() {
  const [command, ...rest] = process.argv.slice(2)
  const options = parseArgs(rest)
  if (command === undefined || command === 'help' || options.help === true) {
    process.stdout.write(USAGE)
    return command === undefined ? 2 : 0
  }
  if (command === 'compare') return await compareCommand(options)
  if (command === 'extract-session') return await extractSessionCommand(options, options._)
  if (command === 'validate-scenarios') return validateScenariosCommand(options, options._)
  throw new UsageError(`unknown command ${JSON.stringify(command)}`)
}

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) {
  main().then(code => {
    process.exitCode = code
  }, error => {
    const message = error instanceof Error ? error.message : String(error)
    process.stderr.write(`tool-parity: error: ${message}\n`)
    if (error instanceof UsageError) process.stderr.write(USAGE)
    process.exitCode = 2
  })
}
