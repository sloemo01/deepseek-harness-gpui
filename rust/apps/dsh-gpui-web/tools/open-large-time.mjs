import { chromium } from 'playwright-core'
const b = await chromium.connectOverCDP('http://127.0.0.1:9222', { timeout: 8000 })
const page = b.contexts().flatMap(c => c.pages()).find(p => p.url().startsWith('dsh-app://'))
if (!page) { console.log('NO PAGE'); process.exit(1) }
// measure re-open timing for the heaviest idle session: navigate home first, then click
const info = await page.evaluate(() => {
  const rows = [...document.querySelectorAll('a,li,[role="button"]')].filter(el => (el.innerText||'').length < 150 && /ago|turn/i.test(el.innerText||''))
  return rows.slice(0,3).map(r => (r.innerText||'').slice(0,60))
})
console.log('candidate rows:', JSON.stringify(info))
const t0 = Date.now()
const clicked = await page.evaluate(() => {
  const rows = [...document.querySelectorAll('a,li,[role="button"]')].filter(el => (el.innerText||'').length < 150 && /ago|turn/i.test(el.innerText||'') && !/running/i.test(el.innerText||''))
  if (!rows.length) return null
  rows[0].click()
  return (rows[0].innerText||'').slice(0,60)
})
if (!clicked) { console.log('no idle session row found'); process.exit(0) }
console.log('clicked:', clicked)
// poll until transcript text grows large and stable
let last = 0, stable = 0
for (let i = 0; i < 120; i++) {
  const len = await page.evaluate(() => document.body.innerText.length).catch(() => 0)
  if (len > 3000 && len === last) { stable++; if (stable >= 3) { console.log('content stable at', Date.now()-t0, 'ms, len', len); process.exit(0) } }
  else stable = 0
  last = len
  await new Promise(r => setTimeout(r, 400))
}
console.log('never stabilized, last len', last)
