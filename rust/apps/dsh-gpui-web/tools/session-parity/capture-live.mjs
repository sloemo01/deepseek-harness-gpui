import { spawn } from 'node:child_process'
import { createHash, randomUUID } from 'node:crypto'
import { existsSync } from 'node:fs'
import { mkdir, readFile, rm, writeFile } from 'node:fs/promises'
import { homedir } from 'node:os'
import { dirname, join, resolve } from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'
import { constants, zstdCompressSync } from 'node:zlib'

const here = dirname(fileURLToPath(import.meta.url))
const gpuiRoot = resolve(here, '../../../..')
const oracleRoot = process.env.DSH_ORACLE_ROOT ?? resolve(gpuiRoot, '../..', 'dsh-oracle-node')
const { default: WebSocket } = await import(pathToFileURL(join(oracleRoot, 'node_modules/.pnpm/node_modules/ws/wrapper.mjs')).href)
const sessionId = 'session-11111111-1111-4111-8111-111111111111'
const forkedLabel = 'session.forked'

function parseArgs(argv) {
	const args = {
		scenarios: join(here, 'scenarios', 'session-surfaces.jsonl'),
		captureRoot: '/tmp/dsh-live-captures',
		workRoot: '/tmp/dsh-live-parity',
		dist: join(gpuiRoot, 'apps', 'web', 'dist'),
	}
	for (let index = 0; index < argv.length; index += 1) {
		const key = argv[index]
		if (!key.startsWith('--')) throw new Error(`unexpected argument ${key}`)
		const name = key.slice(2)
		if (name === 'scenario' || name === 'side') args[name] = argv[++index]
		else if (name in args) args[name] = argv[++index]
		else throw new Error(`unknown option ${key}`)
	}
	if (!args.scenario) throw new Error('--scenario is required')
	if (!['oracle', 'native'].includes(args.side)) throw new Error('--side must be oracle or native')
	return args
}

function readScenarios(path) {
	return readFile(path, 'utf8').then((text) => text.trim().split('\n').filter(Boolean).map((line) => JSON.parse(line)))
}

function zstd(input) {
	return zstdCompressSync(input, { params: { [constants.ZSTD_c_checksumFlag]: 1 } })
}

function encodeSessionId(raw) {
	let out = ''
	for (let index = 0; index < raw.length; index += 1) {
		const ch = raw[index]
		out += /^[A-Za-z0-9._-]$/.test(ch) && ch !== '~' ? ch : `~${raw.charCodeAt(index).toString(16).toUpperCase().padStart(4, '0')}`
	}
	return out
}

function projectKey(cwd) {
	let readable = ''
	let separator = false
	for (let index = 0; index < cwd.length; index += 1) {
		const ch = cwd[index]
		if (ch === '/' || ch === '\\' || ch === ':') {
			if (!separator) readable += '-'
			separator = true
		} else if (ch !== '~' && /^[A-Za-z0-9._-]$/.test(ch)) {
			readable += ch
			separator = false
		} else {
			readable += `~${cwd.charCodeAt(index).toString(16).toUpperCase().padStart(4, '0')}`
			separator = false
		}
	}
	return `--${(readable.replace(/^-+/, '') || 'root').slice(0, 251)}--`
}

function userMessage(text, id) {
	return {
		type: 'user/message',
		surfaceOp: 'append',
		data: {
			content: [{ type: 'text', text }],
			source: { kind: 'user', clientTimeZone: 'UTC' },
			role: 'user',
			id,
		},
	}
}

function assistantMessage(text, id, turn, time) {
	const stream = [
		{ type: 'chunk', time, chunk: { type: 'block-start', index: 0, blockType: 'text' } },
		{ type: 'text-chunks', time0: time, index: 0, dt: [], texts: [text] },
		{ type: 'chunk', time, chunk: { type: 'block-end', index: 0, block: { type: 'text', text } } },
		{ type: 'chunk', time, chunk: { type: 'usage', usage: { inputTokens: 1, outputTokens: 1 } } },
		{ type: 'chunk', time, chunk: { type: 'finish', reason: { kind: 'stop' } } },
	]
	return {
		type: 'assistant/message',
		surfaceOp: 'append',
		data: {
			turn,
			step: 1,
			message: {
				role: 'assistant',
				content: [{ type: 'text', text }],
				source: { kind: 'model', provider: 'fixture', model: 'fixture-1' },
				id,
			},
			usage: { inputTokens: 1, outputTokens: 1 },
			stream,
		},
	}
}

function twoTurnRows(baseTime) {
	const rows = []
	const push = (type, data, extra = {}) => rows.push({ type, data, ...extra })
	push('turn/start', { turn: 1 })
	push('step/start', { turn: 1, step: 1 })
	rows.push(userMessage('hello parity', 'message-user-1'))
	rows.push(assistantMessage('parity answer', 'message-assistant-1', 1, baseTime + 3000))
	push('step/end', { turn: 1, step: 1 })
	push('turn/end', { turn: 1, reason: { kind: 'completed' } })
	push('turn/start', { turn: 2 })
	push('step/start', { turn: 2, step: 1 })
	rows.push(userMessage('second probe', 'message-user-2'))
	rows.push(assistantMessage('second answer', 'message-assistant-2', 2, baseTime + 9000))
	push('step/end', { turn: 2, step: 1 })
	push('turn/end', { turn: 2, reason: { kind: 'completed' } })
	return rows.map((row, seq) => ({ ...row, seq, time: baseTime + seq * 1000 }))
}

function writeSession(root, workspace, id, baseTime = 1700000000000, headerExtra = {}) {
	const rows = twoTurnRows(baseTime)
	const header = {
		type: 'session',
		version: 4,
		id,
		createdAt: baseTime - 1000,
		cwd: workspace,
		isSeeded: false,
		delegationDepth: 0,
		...headerExtra,
	}
	const dir = join(root, projectKey(workspace), encodeSessionId(id))
	return mkdir(dir, { recursive: true }).then(() => {
		const headerFrame = zstd(`${JSON.stringify(header)}\n`)
		const eventsFrame = zstd(`${rows.map((row) => JSON.stringify(row)).join('\n')}\n`)
		return writeFile(join(dir, 'session.v4.jsonl.zstd'), Buffer.concat([headerFrame, eventsFrame]))
	})
}

async function seedScenario(scenario, sessionsRoot, workspace) {
	for (const step of scenario.setup ?? []) {
		if (step.kind === 'ensure-no-sessions') continue
		if (step.kind === 'seed-session') {
			const headerExtra = {}
			if (typeof step.parentSessionId === 'string') headerExtra.parentSession = step.parentSessionId === '$session:alpha' ? sessionId : step.parentSessionId
			if (typeof step.origin === 'string') headerExtra.origin = step.origin
			await writeSession(sessionsRoot, workspace, step.sessionId ?? sessionId, step.baseTime ?? 1700000000000, headerExtra)
			continue
		}
		if (step.kind === 'seed-many-sessions') {
			const count = step.count ?? 1000
			const writes = []
			for (let index = 0; index < count; index += 1) {
				const suffix = String(index).padStart(6, '0')
				writes.push(writeSession(sessionsRoot, workspace, `session-mass-${suffix}-0000-4000-8000-000000000000`, 1700000000000 + index * 100000))
			}
			await Promise.all(writes)
			continue
		}
		if (step.kind === 'append-after-follow-open') continue
		throw new Error(`unsupported setup kind ${step.kind}`)
	}
}

function resolvePlaceholders(value, bindings) {
	if (typeof value === 'string') {
		if (value === '$session:alpha') return bindings['session.alpha']
		if (value === '$session:forked') return bindings[forkedLabel]
		return value
	}
	if (Array.isArray(value)) return value.map((item) => resolvePlaceholders(item, bindings))
	if (value && typeof value === 'object') {
		return Object.fromEntries(Object.entries(value).map(([key, item]) => [key, resolvePlaceholders(item, bindings)]))
	}
	return value
}

function unaryArgs(endpoint, request) {
	if (endpoint === 'session/list' || endpoint === 'session/trashList') return { _request: {} }
	return { request }
}

function outcomeFromResponse(status, body) {
	if (status < 200 || status >= 300) {
		return { status: 'error', error: { code: 'http/status', message: `HTTP ${status}`, details: {} } }
	}
	const result = body?.result
	if (result?.ok === true) return { status: 'ok', value: result.value }
	if (result?.ok === false) return { status: 'error', error: result.error ?? { code: 'remote/error', message: 'remote error', details: {} } }
	return { status: 'error', error: { code: 'capture/protocol', message: `unexpected unary response ${JSON.stringify(body)}`, details: {} } }
}

async function unary(origin, cookie, endpoint, request) {
	const body = {
		type: 'client-request',
		rpcId: randomUUID(),
		method: endpoint,
		payload: { args: unaryArgs(endpoint, request) },
	}
	const response = await fetch(`${origin}/api/${endpoint}`, {
		method: 'POST',
		headers: { 'content-type': 'application/json', cookie },
		body: JSON.stringify(body),
	})
	let parsed = null
	try {
		parsed = await response.json()
	} catch {
		parsed = null
	}
	return outcomeFromResponse(response.status, parsed)
}

function connectStream(origin, cookie) {
	const wsOrigin = origin.replace(/^http:/, 'ws:').replace(/^https:/, 'wss:')
	return new Promise((resolvePromise, rejectPromise) => {
		const socket = new WebSocket(`${wsOrigin}/api/remote.mux`, { headers: { cookie, origin } })
		socket.once('open', () => resolvePromise(socket))
		socket.once('error', rejectPromise)
	})
}

function streamCapture(socket, endpoint, request, stopAfterItems, afterFirstItem) {
	return new Promise((resolvePromise) => {
		const streamId = randomUUID()
		const frames = []
		let downItems = 0
		let settled = false
		let firstAction = null
		const finish = (terminal) => {
			if (settled) return
			settled = true
			clearTimeout(timeout)
			try {
				socket.close()
			} catch {}
			resolvePromise({ frames, terminal })
		}
		const timeout = setTimeout(() => {
			finish({ type: 'error', error: { code: 'capture/timeout', message: 'stream capture timed out', details: {} } })
		}, 15000)
		socket.on('message', (data) => {
			if (settled) return
			let frame
			try {
				frame = JSON.parse(String(data))
			} catch {
				return
			}
			if (frame.streamId !== streamId) return
			if (frame.type === 'item') {
				frames.push({ index: frames.length, direction: 'down', type: 'item', value: frame.value })
				downItems += 1
				if (downItems === 1 && afterFirstItem && !firstAction) {
					firstAction = afterFirstItem().catch((error) => {
						finish({ type: 'error', error: { code: 'capture/setup', message: error.message, details: {} } })
					})
				}
				if (stopAfterItems && downItems >= stopAfterItems) {
					finish({ type: 'capture-ended', reason: 'capture-frame-limit', afterItems: downItems })
				}
				return
			}
			if (frame.type === 'end') finish({ type: 'end' })
			if (frame.type === 'error') finish({ type: 'error', error: frame.error ?? { code: 'remote/error', message: 'remote stream error', details: {} } })
		})
		socket.on('close', () => {
			if (!settled) finish({ type: 'error', error: { code: 'capture/socket-closed', message: 'stream socket closed before terminal', details: {} } })
		})
		socket.on('error', (error) => {
			finish({ type: 'error', error: { code: 'capture/socket', message: error.message, details: {} } })
		})
		socket.send(JSON.stringify({
			type: 'open',
			streamId,
			endpoint,
			payload: { args: { request } },
		}))
	})
}

function startProcess(command, args, options) {
	const child = spawn(command, args, {
		cwd: options.cwd,
		env: { ...process.env, ...options.env },
		stdio: ['ignore', 'pipe', 'pipe'],
	})
	child.outputText = ''
	child.stdout.on('data', (chunk) => {
		child.outputText += String(chunk)
	})
	child.stderr.on('data', (chunk) => {
		child.outputText += String(chunk)
	})
	return child
}

async function waitForEntryUrl(child, timeoutMs = 180000) {
	const started = Date.now()
	while (Date.now() - started < timeoutMs) {
		if (child.exitCode !== null) throw new Error(`host exited ${child.exitCode}: ${child.outputText.slice(-4000)}`)
		const match = child.outputText.match(/dsh web: (http:\/\/\S+)/)
		if (match) return match[1]
		await new Promise((resolvePromise) => setTimeout(resolvePromise, 250))
	}
	throw new Error(`timed out waiting for host URL: ${child.outputText.slice(-4000)}`)
}

async function stopProcess(child) {
	if (child.exitCode !== null) return
	child.kill('SIGTERM')
	const started = Date.now()
	while (child.exitCode === null && Date.now() - started < 10000) {
		await new Promise((resolvePromise) => setTimeout(resolvePromise, 100))
	}
	if (child.exitCode === null) child.kill('SIGKILL')
}

async function obtainCookie(entryUrl) {
	const response = await fetch(entryUrl, { redirect: 'manual' })
	const cookie = response.headers.get('set-cookie')?.split(';', 1)[0]
	if (!cookie) throw new Error(`host did not issue an authentication cookie (HTTP ${response.status})`)
	return { cookie, origin: new URL(entryUrl).origin }
}

function freePort() {
	return new Promise((resolvePromise, rejectPromise) => {
		import('node:net').then(({ createServer }) => {
			const server = createServer()
			server.listen(0, '127.0.0.1', () => {
				const port = server.address().port
				server.close(() => resolvePromise(port))
			})
			server.on('error', rejectPromise)
		})
	})
}

async function startHost(side, port, home, stateRoot, dist, workRoot) {
	if (side === 'oracle') {
		const patchPath = join(workRoot, 'oracle-search.patch.yml')
		await writeFile(patchPath, "- id: session-query-sqlite\n  config:\n    path: ':memory:'\n    openAt: first-search\n")
		return startProcess(process.execPath, [join(oracleRoot, 'apps/cli/lib/bin.js'), 'web', '--patch', patchPath, '--no-open', '--port', String(port)], {
			cwd: oracleRoot,
			env: { DSH_HOME: home },
		})
	}
	const binary = join(gpuiRoot, 'target', 'release', 'dsh-web')
	if (!existsSync(binary)) throw new Error(`native dsh-web binary is missing: ${binary}`)
	return startProcess(binary, ['--port', String(port), '--dist', dist], {
		cwd: gpuiRoot,
		env: {
			DSH_HOME: home,
			DSH_WEB_STATE_DIR: stateRoot,
			DSH_RUNTIME_DIR: oracleRoot,
		},
	})
}

async function main() {
	const args = parseArgs(process.argv.slice(2))
	const scenarios = await readScenarios(args.scenarios)
	const scenario = scenarios.find((row) => row.id === args.scenario)
	if (!scenario) throw new Error(`unknown scenario ${args.scenario}`)
	const safeId = args.scenario.replaceAll('.', '-')
	const home = args.side === 'native' ? join(args.workRoot, 'native-home') : join(args.workRoot, 'oracle-home', safeId)
	const stateRoot = join(args.workRoot, args.side, 'state', safeId)
	const sessionsRoot = args.side === 'native' ? join(stateRoot, 'sessions') : join(home, 'sessions')
	const workspace = join(home, 'workspace')
	await rm(stateRoot, { recursive: true, force: true })
	if (args.side === 'oracle') await rm(home, { recursive: true, force: true })
	await mkdir(workspace, { recursive: true })
	await mkdir(sessionsRoot, { recursive: true })
	await seedScenario(scenario, sessionsRoot, workspace)
	const port = await freePort()
	const child = await startHost(args.side, port, home, stateRoot, args.dist, args.workRoot)
	let captureComplete = false
	const operations = []
	const bindings = { 'session.alpha': sessionId }
	try {
		const entryUrl = await waitForEntryUrl(child)
		const { cookie, origin } = await obtainCookie(entryUrl)
		const socket = scenario.operations.some((operation) => operation.kind === 'stream') ? await connectStream(origin, cookie) : null
		for (const [operationIndex, operation] of scenario.operations.entries()) {
			const request = resolvePlaceholders(operation.request ?? {}, bindings)
			if (operation.kind === 'unary') {
				const outcome = await unary(origin, cookie, operation.endpoint, request)
				if (operation.endpoint === 'session/fork' && outcome.status === 'ok') {
					const forked = outcome.value?.sessionId ?? outcome.value?.forkedSessionId ?? outcome.value?.id
					if (typeof forked === 'string') bindings[forkedLabel] = forked
				}
				operations.push({
					captureFormat: 'dsh.session-wire-capture/v1',
					type: 'unary',
					captureSeq: operationIndex + 1,
					operation: operation.id,
					endpoint: operation.endpoint,
					request,
					outcome,
				})
				continue
			}
			if (!socket) throw new Error('stream operation without a stream socket')
			const stopAfterItems = operation.capture?.stopAfterItems
			const needsAppend = (scenario.setup ?? []).some((step) => step.kind === 'append-after-follow-open')
			const captured = await streamCapture(socket, operation.endpoint, request, stopAfterItems, needsAppend
				? () => unary(origin, cookie, 'session/rename', { sessionId: bindings['session.alpha'], title: 'Renamed parity' }).then(() => {})
				: null)
			operations.push({
				captureFormat: 'dsh.session-wire-capture/v1',
				type: 'stream',
				captureSeq: operationIndex + 1,
				operation: operation.id,
				endpoint: operation.endpoint,
				request,
				frames: captured.frames,
				terminal: captured.terminal,
			})
		}
		captureComplete = true
	} finally {
		await stopProcess(child)
	}
	const environment = {
		homeDir: home,
		sessionsRoot,
		workspaceRoot: workspace,
	}
	const header = {
		type: 'capture',
		captureFormat: 'dsh.session-wire-capture/v1',
		side: args.side,
		scenarioId: args.scenario,
		runId: createHash('sha256').update(`${args.side}:${args.scenario}:${Date.now()}`).digest('hex').slice(0, 16),
		capturedAt: new Date().toISOString(),
		captureComplete,
		implementation: {
			name: args.side === 'oracle' ? 'oracle-typescript-web' : 'native-dsh-web',
			version: '0.2.3-alpha.2',
		},
		environment,
		identityBindings: { 'session.alpha': sessionId },
		pathMap: {
			$HOME: home,
			$SESSIONS_ROOT: sessionsRoot,
			$WORKSPACE: workspace,
		},
		transport: {
			unary: 'POST /api/<endpoint>',
			stream: 'WebSocket /api/remote.mux',
		},
	}
	const outDir = join(args.captureRoot, args.scenario)
	await mkdir(outDir, { recursive: true })
	const outPath = join(outDir, `${args.side}.capture.jsonl`)
	const lines = [header, ...operations].map((row) => JSON.stringify(row)).join('\n')
	await writeFile(outPath, `${lines}\n`)
	console.log(`${outPath} complete=${captureComplete} operations=${operations.length}`)
}

main().catch((error) => {
	console.error(error.stack || error.message)
	process.exitCode = 1
})
