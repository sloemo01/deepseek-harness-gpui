import { chromium } from 'playwright-core'
const port = process.argv[2] || '9522'
const browser = await chromium.connectOverCDP(`http://127.0.0.1:${port}`, { timeout: 15000 })
const app = browser.contexts().flatMap(c => c.pages()).find(p => p.url().startsWith('dsh-app://'))
if (!app) { console.log('NO-APP-PAGE'); process.exit(1) }
await new Promise(r => setTimeout(r, 3000))
const clickText = async (txt) => app.evaluate((t) => {
  const btn = Array.from(document.querySelectorAll('button,div[role=button],div')).find(b =>
    b.innerText && b.innerText.trim() === t && b.getBoundingClientRect().width > 0 && b.getBoundingClientRect().width < 500)
  if (!btn) return false
  btn.click()
  return true
}, txt)
// drive workspace selection if needed
for (let step = 0; step < 3; step += 1) {
  const t = await app.evaluate(() => document.body.innerText)
  if (t.includes('Describe what you want to build') || t.includes('Message or run a task')) break
  if (t.includes('Choose workspace')) {
    await clickText('Choose workspace')
    await new Promise(r => setTimeout(r, 2500))
  }
  if (await clickText('Default workspace')) {
    await new Promise(r => setTimeout(r, 2500))
  }
}
await new Promise(r => setTimeout(r, 3000))
const state = await app.evaluate(() => {
  const t = document.body.innerText
  const rows = Array.from(document.querySelectorAll('div[class*=sessionRow]')).filter(e => e.getBoundingClientRect().width > 100 && !e.innerText.trim().startsWith('New Session')).length
  return JSON.stringify({
    loadingWorkspaces: t.includes('Loading workspaces'),
    composerReady: t.includes('Describe what you want to build') || t.includes('Message or run a task'),
    rows,
    tail: t.slice(-140).replace(/\n/g, '|'),
  })
})
console.log(state)
process.exit(0)
