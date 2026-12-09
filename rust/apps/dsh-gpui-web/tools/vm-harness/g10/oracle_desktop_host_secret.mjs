// Scratch harness: run the oracle desktop host the way Electron's host-process.ts does,
// without Electron, and report its readiness. Usage: node oracle_desktop_host.mjs <runtimeDir> <projectDir> <seconds>
import { fork } from 'node:child_process'
import { randomBytes } from 'node:crypto'
import { join } from 'node:path'
import { writeFileSync } from 'node:fs'
const [runtimeDir, projectDir, seconds = '40'] = process.argv.slice(2)
const entry = join(runtimeDir, 'node_modules', '@deepseek-ai', 'dsh-desktop-host', 'lib', 'index.js')
const child = fork(entry, [runtimeDir, projectDir, ''], { cwd: projectDir, execArgv: ['--expose-internals'], stdio: ['ignore', 'inherit', 'inherit', 'ipc'] })
child.on('message', (m) => {
  if (m?.type === 'starting') { const secret = randomBytes(32).toString('base64url'); writeFileSync(join(projectDir, 'g10-desktop-secret'), secret, { mode: 0o600 }); child.send({ type: 'desktop-auth', secret }) }
  else if (m?.type === 'ready') console.log('[harness] ready', m.url)
  else console.log('[harness] message', m?.type)
})
child.on('exit', (code) => { console.log('[harness] exit', code); process.exit(0) })
setTimeout(() => { child.send({ type: 'shutdown' }); setTimeout(() => child.kill('SIGTERM'), 3000) }, Number(seconds) * 1000)
