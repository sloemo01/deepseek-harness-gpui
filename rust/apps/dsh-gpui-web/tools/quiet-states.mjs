// Post-soak quiet-state series: measures memory in labeled states by driving the oracle UI.
// usage: node quiet-states.mjs   (assumes oracle up, CDP 9222)
import { chromium } from 'playwright-core'
import { execSync } from 'child_process'

const snap = (label) => {
  try { execSync(`python3 /tmp/oracle-mem.py ${label}`, { stdio: 'inherit' }) } catch (e) { console.log('snap fail', label) }
}
const sleep = (ms) => new Promise(r => setTimeout(r, ms))

const b = await chromium.connectOverCDP('http://127.0.0.1:9222', { timeout: 15000 })
const page = b.contexts().flatMap(c => c.pages()).find(p => p.url().startsWith('dsh-app://'))
if (!page) { console.log('NO PAGE'); process.exit(1) }

// state 1: home idle (navigate home if possible)
try {
  const homeBtn = await page.$('text=Home') || await page.$('[aria-label*="Home" i]')
  if (homeBtn) { await homeBtn.click(); await sleep(3000) }
} catch {}
snap('quiet-home-idle')

// state 2: open the LARGEST idle (non-running) session, measure static open
const sessions = await page.evaluate(() => {
  const rows = [...document.querySelectorAll('[class*="session" i]')]
  return document.body.innerText.length
})
// click first session row in sidebar that isn't running
const clicked = await page.evaluate(() => {
  const items = [...document.querySelectorAll('a, [role="button"], li')]
  const cand = items.find(el => /turns?|ago|session/i.test(el.innerText || '') && el.innerText.length < 200 && !/running/i.test(el.innerText || ''))
  if (cand) { cand.click(); return (cand.innerText || '').slice(0, 80) }
  return null
})
console.log('opened session candidate:', clicked)
await sleep(8000)
snap('quiet-session-open-static')

// measure content-visible time already done separately; state 3: menus open
await page.keyboard.press('Escape').catch(() => {})
const settingsOpened = await page.evaluate(() => {
  const btns = [...document.querySelectorAll('button, [role="button"]')]
  const s = btns.find(el => /settings/i.test(el.getAttribute('aria-label') || el.innerText || ''))
  if (s) { s.click(); return true }
  return false
})
console.log('settings opened:', settingsOpened)
await sleep(4000)
snap('quiet-menus-open')
await page.keyboard.press('Escape').catch(() => {})
await sleep(2000)

console.log('DONE — idle-after requires 30min wait, snap manually with label quiet-idle-after-30min')
process.exit(0)
