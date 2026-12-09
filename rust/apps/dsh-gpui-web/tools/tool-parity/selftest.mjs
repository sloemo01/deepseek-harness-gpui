#!/usr/bin/env node
/** Local dependency-free self-test suite for the comparator scaffold. */

import { mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { spawnSync } from 'node:child_process'
import { fileURLToPath } from 'node:url'

import { compressZstdFrame, decodeSessionLog } from './lib/session-log.mjs'

const root = dirname(fileURLToPath(import.meta.url))
const cli = join(root, 'tool-parity.mjs')
const fixtures = join(root, 'fixtures', 'selftest')
let passed = 0
let failed = 0

function assert(condition, message) {
  if (!condition) throw new Error(message)
}

function test(name, fn) {
  return Promise.resolve()
    .then(fn)
    .then(() => {
      passed++
      console.log(`ok ${passed + failed} - ${name}`)
    })
    .catch(error => {
      failed++
      console.error(`not ok ${passed + failed} - ${name}: ${error instanceof Error ? error.message : String(error)}`)
    })
}

function run(args) {
  return spawnSync(process.execPath, [cli, ...args], { cwd: root, encoding: 'utf8' })
}

function compareArgs(scenario, oracle, native, extra = []) {
  return [
    'compare',
    '--scenario', join(fixtures, scenario),
    '--oracle', join(fixtures, oracle),
    '--native', join(fixtures, native),
    '--format', 'json',
    ...extra,
  ]
}

function report(proc) {
  if (proc.stdout.trim() === '') throw new Error(`no JSON report on stdout; stderr=${proc.stderr}`)
  return JSON.parse(proc.stdout)
}

const eventArgs = [
  '--oracle-events', join(fixtures, 'pass-oracle.events.jsonl'),
  '--native-events', join(fixtures, 'pass-native.events.jsonl'),
]

await test('passing canonical result and durable event comparison', () => {
  const proc = run(compareArgs('scenario-basic.jsonl', 'pass-oracle.results.jsonl', 'pass-native.results.jsonl', eventArgs))
  assert(proc.status === 0, `expected exit 0, got ${proc.status}: ${proc.stderr}`)
  const out = report(proc)
  assert(out.status === 'pass' && out.diffCount === 0, `expected pass without diffs, got ${out.status}/${out.diffCount}`)
})

await test('exact mismatch JSON path', () => {
  const proc = run(compareArgs('scenario-basic.jsonl', 'pass-oracle.results.jsonl', 'mismatch-native.results.jsonl', eventArgs))
  assert(proc.status === 1, `expected exit 1, got ${proc.status}`)
  const out = report(proc)
  assert(out.diffs.some(diff => diff.path === '$.results[0].result.content[0].text'), `missing exact content path in ${JSON.stringify(out.diffs)}`)
})

await test('malformed JSONL reports line number without echoing content', () => {
  const proc = run(compareArgs('scenario-basic.jsonl', 'malformed.results.jsonl', 'pass-native.results.jsonl', eventArgs))
  assert(proc.status === 2, `expected exit 2, got ${proc.status}`)
  assert(proc.stderr.includes('malformed.results.jsonl:3'), `stderr lacks line 3: ${proc.stderr}`)
  assert(!proc.stderr.includes('{broken'), 'stderr echoed malformed input content')
})

await test('malformed raw arguments string remains a valid fixed batch input', () => {
  const proc = run(compareArgs('scenario-malformed-args.jsonl', 'malformed-args-oracle.results.jsonl', 'malformed-args-native.results.jsonl'))
  assert(proc.status === 0, `expected exit 0, got ${proc.status}: ${proc.stderr}`)
  assert(report(proc).status === 'pass', 'malformed-argument failure captures should compare equal')
})

await test('strict durable event order mismatch has exact event path', () => {
  const proc = run(compareArgs('scenario-basic.jsonl', 'pass-oracle.results.jsonl', 'pass-native.results.jsonl', [
    '--oracle-events', join(fixtures, 'pass-oracle.events.jsonl'),
    '--native-events', join(fixtures, 'order-native.events.jsonl'),
  ]))
  assert(proc.status === 1, `expected exit 1, got ${proc.status}`)
  const out = report(proc)
  assert(out.diffs.some(diff => diff.path === '$.durableEvents[0].type'), `missing exact event order path in ${JSON.stringify(out.diffs)}`)
})

await test('explicit ids/time/seq/home/workspace/job normalization', () => {
  const proc = run(compareArgs('scenario-normalization.jsonl', 'normalization-oracle.results.jsonl', 'normalization-native.results.jsonl', eventArgs))
  assert(proc.status === 0, `expected exit 0, got ${proc.status}: ${proc.stderr}`)
  const out = report(proc)
  assert(out.status === 'pass', `expected normalization pass, got diffs ${JSON.stringify(out.diffs)}`)
  assert(out.normalization.ruleCount >= 6, 'expected all normalization rule groups')
})

await test('no implicit normalization', () => {
  const proc = run(compareArgs('scenario-no-normalization.jsonl', 'normalization-oracle.results.jsonl', 'normalization-native.results.jsonl', eventArgs))
  assert(proc.status === 1, `expected exit 1, got ${proc.status}`)
  const out = report(proc)
  assert(out.diffCount > 0, 'unnormalized captures should differ')
  assert(out.normalization.ruleCount === 0, 'normalization rules should be absent')
})

await test('default URL/auth/cookie/api-key redaction hides synthetic secrets', () => {
  const passProc = run(compareArgs('scenario-redaction.jsonl', 'redaction-oracle.results.jsonl', 'redaction-native.results.jsonl'))
  assert(passProc.status === 0, `expected redacted secret-only difference to pass, got ${passProc.status}: ${passProc.stderr}`)
  const passOut = report(passProc)
  assert(passOut.redaction.enabled === true && passOut.redaction.redactedValues > 0, 'redaction count missing')
  const proc = run(compareArgs('scenario-redaction.jsonl', 'redaction-oracle.results.jsonl', 'redaction-mismatch-native.results.jsonl'))
  assert(proc.status === 1, `expected visible mismatch exit 1, got ${proc.status}`)
  const out = report(proc)
  assert(out.diffs.some(diff => diff.path === '$.results[0].result.value.visible'), `missing visible redaction-control path in ${JSON.stringify(out.diffs)}`)
  assert(!proc.stdout.includes('synthetic-oracle-secret') && !proc.stdout.includes('synthetic-native-secret'), 'report leaked synthetic secret')
  assert(!proc.stdout.includes('synthetic-oracle-key') && !proc.stdout.includes('synthetic-native-key'), 'report leaked synthetic api key')
})

await test('zstd session extraction reads concatenated frames', async () => {
  const tmp = mkdtempSync(join(fixtures, '.tmp-zstd-'))
  try {
    const header = JSON.stringify({ type: 'session', version: 4, id: 'selftest', createdAt: 1, isSeeded: false, delegationDepth: 0 }) + '\n'
    const event = JSON.stringify({ type: 'tool/call', seq: 1, time: 2, data: { turn: 1, step: 1, callId: 'call-fixed-1', name: 'parity_echo', arguments: '{}' } }) + '\n'
    const frames = Buffer.concat([await compressZstdFrame(header), await compressZstdFrame(event)])
    const artifact = join(tmp, 'session.v4.jsonl.zstd')
    writeFileSync(artifact, frames)
    const proc = run(['extract-session', artifact])
    assert(proc.status === 0, `expected exit 0, got ${proc.status}: ${proc.stderr}`)
    const rows = proc.stdout.trim().split('\n').map(line => JSON.parse(line))
    assert(rows[0].schema === 'dsh.tool-parity.session-header/v1', 'missing extracted session header row')
    assert(rows[0].metadata.compression === 'zstd' && rows[0].metadata.frames === 2, `bad zstd metadata ${JSON.stringify(rows[0].metadata)}`)
    assert(rows[1].event.type === 'tool/call', 'missing extracted tool/call row')
  } finally {
    rmSync(tmp, { recursive: true, force: true })
  }
})

await test('recover-torn mode can recover a nearly complete final zstd frame', async () => {
  const plaintext = JSON.stringify({ type: 'session', version: 4 }) + '\n'
    + JSON.stringify({ type: 'tool/call', seq: 1, time: 2, data: { callId: 'call-fixed-1' } }) + '\n'
  const full = await compressZstdFrame(plaintext)
  const decoded = await decodeSessionLog(full.subarray(0, full.length - 2), { recoverTorn: true, source: 'synthetic-torn' })
  if (decoded.events.length !== 1) throw new Error(`expected one recovered event, got ${decoded.events.length}`)
  if (!decoded.warnings.some(warning => warning.includes('torn final'))) throw new Error('missing torn-frame warning')
})

if (failed > 0) {
  console.error(`selftest: ${passed} passed, ${failed} failed`)
  process.exitCode = 1
} else {
  console.log(`selftest: ${passed} passed, 0 failed`)
}
