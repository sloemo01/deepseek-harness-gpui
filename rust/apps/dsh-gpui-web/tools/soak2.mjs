// Oracle soak v2: bootstrap N sessions with content, then rotate across the
// sidebar rows submitting varied turns whenever the viewed session is idle.
import { chromium } from 'playwright-core'
import { appendFileSync, writeFileSync } from 'node:fs'

const TARGET = Number(process.argv[2] || 3000)
const SESSIONS_WANTED = Number(process.argv[3] || 5)
const LOG = '/tmp/soak-log.jsonl'

const PROMPTS = [
  n => `Write a python script util${n}.py that implements a LRU cache class with get/put/eviction, run it with a small self-test that exercises eviction order, and fix any errors until it passes. Tell me the final eviction order it printed.`,
  n => `Explore the file tree of this workspace with shell commands (find, ls, wc). Summarize the structure: what kinds of files exist, how many of each, and which directory is largest. Save your summary to tree-report-${n}.md.`,
  n => `Create a CSV file data${n}.csv with 200 rows of synthetic sensor readings (timestamp, sensor_id, value), then write a python script that computes per-sensor mean/stddev, run it, and paste the top-3 noisiest sensors in your answer.`,
  n => `Create a small python module shapes${n}.py with Rectangle and Circle classes computing areas, then refactor it to use a shared base class with an abstract area method, run a quick demo of both, and explain what changed.`,
  n => `Explain how TCP congestion control works in detail (slow start, AIMD, fast retransmit). Then answer this follow-up in the same response: why does TCP perform poorly on high-bandwidth high-latency links and what does BBR do differently?`,
  n => `Write a shell one-liner pipeline that finds the 5 largest files under your workspace directory, then analyze the output: what types are they, and total their sizes. Create analysis-${n}.txt with your findings.`,
  n => `Implement a small expression evaluator calc${n}.py supporting + - * / and parentheses using recursive descent parsing. Test it on "(2+3)*4-10/5" and a few more expressions, fix bugs until correct, and report the results.`,
  n => `Read three files you find in this workspace (your choice) and write a detailed 300-word critique of their contents or structure. Mention the number ${n} in your first sentence.`,
  n => `Write a python script net${n}.py that generates a random directed graph with 30 nodes, finds all cycles using DFS, run it twice with different seeds and compare the cycle counts. Report both runs.`,
  n => `Create a markdown documentation file spec-${n}.md describing a tiny REST API for a todo list (5 endpoints with methods, paths, request/response JSON examples), then write a python script that parses your markdown and verifies every endpoint has both a request and response example. Run it and report pass/fail per endpoint.`,
]

const log = (entry) => appendFileSync(LOG, JSON.stringify({ ts: Date.now(), ...entry }) + '\n')
const sleep = (ms) => new Promise(r => setTimeout(r, ms))

const browser = await chromium.connectOverCDP('http://127.0.0.1:9222', { timeout: 15000 })
const pages = browser.contexts().flatMap(c => c.pages())
const app = pages.find(p => p.url().startsWith('dsh-app://'))
if (!app) { console.log('no app page'); process.exit(1) }

const rows = () => app.evaluate(() =>
  Array.from(document.querySelectorAll('div[class*=sessionRow]'))
    .filter(e => e.getBoundingClientRect().width > 100 && !e.innerText.trim().startsWith('New Session'))
    .map(e => ({ title: e.innerText.trim().replace(/\n/g, ' ').slice(0, 44), x: Math.round(e.getBoundingClientRect().x + 100), y: Math.round(e.getBoundingClientRect().y + e.getBoundingClientRect().height / 2) })))

const busyState = () => app.evaluate(() => {
  const tail = document.body.innerText.slice(-600)
  const running = tail.includes('···') || tail.includes('Deep diving') || /[A-Za-z]+ for [0-9]+s/.test(tail)
  const confirmBtn = Array.from(document.querySelectorAll('button')).find(b => /^(Allow|Confirm|Approve|Run|Yes|Enable)/.test(b.innerText.trim()) && b.getBoundingClientRect().width > 0)
  if (confirmBtn) confirmBtn.click()
  return { running, confirm: confirmBtn ? confirmBtn.innerText.trim() : null }
})

const submitPrompt = async (prompt) => {
  await app.evaluate(() => {
    const composer = document.querySelector('textarea,[contenteditable=true]')
    if (composer) composer.focus()
  })
  await app.keyboard.type(prompt, { delay: 2 })
  await app.keyboard.press('Enter')
}

const clickNewSession = () => app.evaluate(() => {
  const btn = Array.from(document.querySelectorAll('button')).find(b => b.innerText.trim().startsWith('New Session') && b.getBoundingClientRect().y < 200)
  if (!btn) return false
  btn.click()
  return true
})

let submitted = 0
console.log('soak2 start')
log({ event: 'start-v2' })

// Bootstrap: ensure SESSIONS_WANTED content-bearing sessions exist.
let guard = 0
while ((await rows()).length < SESSIONS_WANTED && guard < 40) {
  guard += 1
  if (!(await clickNewSession())) break
  await sleep(1200)
  const n = submitted + 1
  await submitPrompt(PROMPTS[n % PROMPTS.length](n))
  submitted += 1
  log({ event: 'submit', n, phase: 'bootstrap' })
  // Give the turn time to register the session, then move on — rotation parallelizes.
  await sleep(12000)
}
console.log('bootstrap done, rows:', (await rows()).length, 'submitted:', submitted)

let rotation = 0
while (submitted < TARGET) {
  try {
    const list = await rows()
    if (list.length === 0) { await sleep(2000); continue }
    const target = list[rotation % list.length]
    rotation += 1
    await app.mouse.click(target.x, target.y)
    await sleep(500)
    const state = await busyState()
    if (state.running) {
      await sleep(1000)
      continue
    }
    const n = submitted + 1
    await submitPrompt(PROMPTS[n % PROMPTS.length](n))
    submitted += 1
    log({ event: 'submit', n, kind: n % PROMPTS.length, title: target.title })
    if (submitted % 20 === 0) {
      writeFileSync('/tmp/soak-status.json', JSON.stringify({ ts: Date.now(), submitted, target: TARGET, sessions: list.length }))
      console.log('submitted', submitted)
    }
    await sleep(250)
  } catch (error) {
    log({ event: 'error', message: String(error).slice(0, 160) })
    await sleep(3000)
  }
}
console.log('soak complete', submitted)
log({ event: 'complete', submitted })
