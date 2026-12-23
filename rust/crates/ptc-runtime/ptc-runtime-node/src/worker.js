// Program worker for the Rust Node PTC provider. One process runs one program.
//
// Host to worker (stdin, one JSON object per line):
//   {"t":"run","code":string,"tools":string[],"cwd":string}
//   {"t":"result","id":number,"ok":true,"value":json,"text":string|null,"images":
//     [{"at":(string|number)[],"id":number,"attachmentId","path","width","height"}]}
//     `value` holds null at each `at`, where the program receives an Image.
//   {"t":"result","id":number,"ok":false,"message":string}
//   {"t":"stop"}
// Worker to host (stdout, one JSON object per line):
//   {"t":"ready"}
//   {"t":"call","id":number,"name":string,"args":json}
//   {"t":"log","text":string}
//   {"t":"image","id":number}      show that image at this point of the output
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
const imageIds = new WeakMap()
// Images met while one inspected value is formatted; undefined outside `inspect`.
let shown
class Image {
  constructor() { throw new Error('Images are created by image-producing tools') }
  [nodeInspect.custom]() {
    if (shown !== undefined && imageIds.has(this)) shown.push(imageIds.get(this))
    return this
  }
}
const placeImages = (value, images) => {
  let root = value
  for (const { at, id, attachmentId, path, width, height } of images) {
    const image = Object.freeze(Object.assign(Object.create(Image.prototype), { attachmentId, path, width, height }))
    imageIds.set(image, id)
    if (at.length === 0) { root = image; continue }
    let holder = root
    for (const key of at.slice(0, -1)) holder = holder[key]
    holder[at[at.length - 1]] = image
  }
  return root
}
// Text comes out whole; each image follows the text of the value that holds it.
const programInspect = (...values) => {
  let pendingText = []
  const flush = () => {
    if (pendingText.length > 0) log(pendingText.join(' ') + '\n')
    pendingText = []
  }
  for (const value of values) {
    const known = value !== null && typeof value === 'object'
    if (known && imageIds.has(value)) {
      flush()
      emit({ t: 'image', id: imageIds.get(value) })
    } else if (known && inspectTexts.has(value)) {
      pendingText.push(inspectTexts.get(value))
    } else if (typeof value === 'string') {
      pendingText.push(value)
    } else {
      const found = shown = []
      try {
        pendingText.push(nodeInspect(value, { depth: null, maxArrayLength: null, maxStringLength: null, breakLength: 100 }))
      } finally { shown = undefined }
      if (found.length > 0) flush()
      for (const id of found) emit({ t: 'image', id })
    }
  }
  flush()
  if (values.length === 0) log('\n')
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
      // Exiting drops whatever the pipe has not taken yet.
    }).finally(() => { realWrite('', () => { process.exit(0) }) })
  } else if (message.t === 'result') {
    const entry = pending.get(message.id)
    if (entry === undefined) return
    pending.delete(message.id)
    if (message.ok) {
      const value = placeImages(message.value, message.images)
      if (typeof message.text === 'string' && value !== null && typeof value === 'object') inspectTexts.set(value, message.text)
      entry.resolve(value)
    } else entry.reject(new ToolCallError(message.message, entry.name))
  } else if (message.t === 'stop') {
    process.exit(0)
  }
})
emit({ t: 'ready' })
