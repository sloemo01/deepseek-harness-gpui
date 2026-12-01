// Program worker for the Rust Node PTC provider. One process runs one program.
//
// Host to worker (stdin, one JSON object per line):
//   {"t":"run","code":string,"tools":string[],"cwd":string}
//   {"t":"result","id":number,"ok":true,"value":json,"text":string|null}
//   {"t":"result","id":number,"ok":false,"message":string}
//   {"t":"stop"}
// Worker to host (stdout, one JSON object per line):
//   {"t":"ready"}
//   {"t":"call","id":number,"name":string,"args":json}
//   {"t":"log","text":string}
//   {"t":"done","value":json|null}
//   {"t":"error","kind":"exception","message":string}
'use strict'
const { createInterface } = require('node:readline')
const { inspect: nodeInspect, format } = require('node:util')
const nodeModule = require('node:module')

const emit = (message) => { realWrite(JSON.stringify(message) + '\n') }
const realWrite = process.stdout.write.bind(process.stdout)
const log = (text) => { if (text.length > 0) emit({ t: 'log', text }) }
process.stdout.write = (chunk) => { log(typeof chunk === 'string' ? chunk : Buffer.from(chunk).toString('utf8')); return true }
process.stderr.write = (chunk) => { log(typeof chunk === 'string' ? chunk : Buffer.from(chunk).toString('utf8')); return true }
process.removeAllListeners('warning')
process.env = {}

const consoleLine = (...values) => { log(format(...values) + '\n') }
const programConsole = Object.freeze({
  log: consoleLine, info: consoleLine, debug: consoleLine, warn: consoleLine, error: consoleLine,
})
const inspectTexts = new WeakMap()
const programInspect = (...values) => {
  log(values.map(value => (value !== null && typeof value === 'object' && inspectTexts.has(value))
    ? inspectTexts.get(value)
    : typeof value === 'string' ? value : nodeInspect(value, { depth: 6, breakLength: 100 })).join(' ') + '\n')
}

class ToolCallError extends Error {
  constructor(message, toolName) {
    super(message)
    this.name = 'ToolCallError'
    this.toolName = toolName
  }
}

let nextId = 1
const pending = new Map()
const call = (name, args) => new Promise((resolve, reject) => {
  const id = nextId++
  pending.set(id, { resolve, reject, name })
  emit({ t: 'call', id, name, args: args === undefined ? null : args })
})


async function run(message) {
  const tools = Object.create(null)
  for (const name of message.tools) {
    Object.defineProperty(tools, name, { enumerable: true, value: (args) => call(name, args) })
  }
  process.chdir(message.cwd)
  let source = `async function __program(tools, inspect, console) {\n${message.code}\n}`
  if (typeof nodeModule.stripTypeScriptTypes === 'function') {
    source = nodeModule.stripTypeScriptTypes(source)
  }
  const program = (0, eval)(`(${source})`)
  const value = await program(tools, programInspect, programConsole)
  emit({ t: 'done', value: value === undefined ? null : JSON.parse(JSON.stringify(value)) })
}

const lines = createInterface({ input: process.stdin })
lines.on('line', (line) => {
  const message = JSON.parse(line)
  if (message.t === 'run') {
    run(message).catch((error) => {
      const text = error instanceof Error ? (error.stack ?? `${error.name}: ${error.message}`) : String(error)
      emit({ t: 'error', kind: 'exception', message: text })
    }).finally(() => { process.exit(0) })
  } else if (message.t === 'result') {
    const entry = pending.get(message.id)
    if (entry === undefined) return
    pending.delete(message.id)
    if (message.ok) {
      const value = message.value
      if (typeof message.text === 'string' && value !== null && typeof value === 'object') inspectTexts.set(value, message.text)
      entry.resolve(value)
    } else entry.reject(new ToolCallError(message.message, entry.name))
  } else if (message.t === 'stop') {
    process.exit(0)
  }
})
emit({ t: 'ready' })
