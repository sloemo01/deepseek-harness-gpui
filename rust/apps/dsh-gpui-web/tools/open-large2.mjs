import { chromium } from 'playwright-core'
const b = await chromium.connectOverCDP('http://127.0.0.1:9222', { timeout: 8000 })
const page = b.contexts().flatMap(c => c.pages()).find(p => p.url().startsWith('dsh-app://'))
if (!page) { console.log('NO PAGE'); process.exit(1) }
// go home first
await page.evaluate(() => {
  const h = [...document.querySelectorAll('a,[role="button"],button')].find(el => /^home$/i.test((el.innerText||'').trim()) || /new session/i.test(el.innerText||''))
  if (h) h.click()
})
await new Promise(r => setTimeout(r, 2500))
const t0 = Date.now()
const clicked = await page.evaluate(() => {
  const rows = [...document.querySelectorAll('a,li,[role="button"]')].filter(el => (el.innerText||'').length < 150 && /ago|turn/i.test(el.innerText||'') && !/running/i.test(el.innerText||''))
  if (rows.length < 2) return null
  rows[1].click()
  return (rows[1].innerText||'').slice(0,60)
})
if (!clicked) { console.log('no row'); process.exit(0) }
console.log('clicked:', clicked)
let last = 0, stable = 0, peak = 0
for (let i = 0; i < 150; i++) {
  const len = await page.evaluate(() => document.body.innerText.length).catch(() => 0)
  peak = Math.max(peak, len)
  if (len > 3000 && len === last) { stable++; if (stable >= 3) { console.log('stable at', Date.now()-t0, 'ms, len', len); process.exit(0) } }
  else stable = 0
  last = len
  await new Promise(r => setTimeout(r, 400))
}
console.log('never stabilized, peak len', peak)
