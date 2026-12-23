#!/usr/bin/env node
/**
 * Logging proxy for one model endpoint.
 *
 * Forwards every request unchanged to the configured target and records only
 * the fields that decide reasoning behaviour — the request's `model`,
 * `thinking`, `reasoning_effort`, `output_config` and the response `usage` —
 * plus the HTTP status. Authorization headers, cookies, API keys, prompt text
 * and response text are never read, logged or written.
 *
 *   node proxy.mjs --port 47811 --target https://api.commandcode.ai/provider/v1 \
 *                  [--log /tmp/effort-proxy.jsonl]
 *
 * Point a profile's provider `baseURL` at http://127.0.0.1:<port> and the app
 * keeps using its own credential store; this process only relays the header it
 * receives.
 */
import { createServer } from 'node:http'
import { appendFileSync } from 'node:fs'

function parseArgs(argv) {
  const out = { port: 0, target: undefined, log: undefined }
  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i]
    if (arg === '--port') out.port = Number(argv[++i])
    else if (arg === '--target') out.target = argv[++i]
    else if (arg === '--log') out.log = argv[++i]
    else throw new Error(`unknown argument ${arg}`)
  }
  if (!out.port || !out.target) throw new Error('--port and --target are required')
  return out
}

/** Request fields that decide whether and how the model reasons. */
function requestFields(body) {
  let parsed
  try { parsed = JSON.parse(body) } catch { return { unparsedBytes: body.length } }
  const fields = { model: parsed.model }
  for (const key of ['thinking', 'reasoning_effort', 'output_config', 'thinking_token_budget']) {
    if (parsed[key] !== undefined) fields[key] = parsed[key]
  }
  fields.messages = Array.isArray(parsed.messages) ? parsed.messages.length : undefined
  fields.stream = parsed.stream
  return fields
}

/** `usage` from a JSON body or from the last SSE `data:` frame that carries it. */
function responseUsage(body, contentType) {
  if (contentType.includes('text/event-stream')) {
    let usage
    for (const line of body.split('\n')) {
      if (!line.startsWith('data:')) continue
      const payload = line.slice(5).trim()
      if (payload === '[DONE]') continue
      try {
        const frame = JSON.parse(payload)
        if (frame.usage) usage = frame.usage
      } catch { /* keep-alive or vendor frame */ }
    }
    return usage
  }
  try { return JSON.parse(body).usage } catch { return undefined }
}

const args = parseArgs(process.argv.slice(2))
const target = new URL(args.target)

const server = createServer((request, response) => {
  const chunks = []
  request.on('data', chunk => chunks.push(chunk))
  request.on('end', async () => {
    const body = Buffer.concat(chunks).toString('utf8')
    const started = Date.now()
    const record = {
      at: new Date().toISOString(),
      path: request.url,
      request: requestFields(body),
    }
    // Relay only the headers a client would send; the credential passes through
    // untouched and is never recorded.
    const headers = {}
    for (const name of ['authorization', 'content-type', 'accept', 'x-api-key']) {
      if (request.headers[name] !== undefined) headers[name] = request.headers[name]
    }
    try {
      // Append the request path to the target's own path prefix (e.g. /provider/v1).
      const upstream = await fetch(new URL(`${target.pathname.replace(/\/$/, '')}${request.url}`, target), {
        method: request.method,
        headers,
        body: request.method === 'GET' || request.method === 'HEAD' ? undefined : body,
      })
      const text = await upstream.text()
      record.status = upstream.status
      record.elapsedMs = Date.now() - started
      record.usage = responseUsage(text, upstream.headers.get('content-type') ?? '')
      response.writeHead(upstream.status, {
        'content-type': upstream.headers.get('content-type') ?? 'application/json',
      })
      response.end(text)
    } catch (error) {
      record.status = 'proxy-error'
      record.error = error.message
      response.writeHead(502, { 'content-type': 'application/json' })
      response.end(JSON.stringify({ error: { message: `proxy: ${error.message}` } }))
    }
    const line = JSON.stringify(record)
    if (args.log) appendFileSync(args.log, `${line}\n`)
    console.log(line)
  })
})

server.listen(args.port, '127.0.0.1', () => {
  console.log(`effort-proxy listening on http://127.0.0.1:${args.port} -> ${args.target}`)
  console.log('request fields logged: model, thinking, reasoning_effort, output_config, message count')
  console.log('response fields logged: status, elapsedMs, usage')
})
