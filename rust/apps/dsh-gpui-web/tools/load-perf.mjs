// Cold-start + session-list render timing on the repro instance (port 9522).
// Assumes repro just launched. Measures: launch->CDP page, page->workspace-ready, workspace->rows-rendered.
import { chromium } from 'playwright-core'
const t0 = Number(process.argv[2]) // launch epoch ms
const t = () => Date.now() - t0
const marks = {}
for (let i = 0; i < 90; i += 1) {
  try {
    const browser = await chromium.connectOverCDP('http://127.0.0.1:9522', { timeout: 3000 })
    const app = browser.contexts().flatMap(c => c.pages()).find(p => p.url().startsWith('dsh-app://'))
    if (app) {
      marks.cdpPageMs = t()
      // click through workspace selection
      for (let step = 0; step < 40; step += 1) {
        const state = await app.evaluate(() => {
          const txt = document.body.innerText
          const rows = Array.from(document.querySelectorAll('div[class*=sessionRow]')).filter(e => e.getBoundingClientRect().width > 100 && !e.innerText.trim().startsWith('New Session')).length
          return { ready: txt.includes('Describe what you want to build') || txt.includes('Message or run a task'), rows, chooseWs: txt.includes('Choose workspace'), loading: txt.includes('Loading workspaces') }
        })
        if (state.rows > 0 && marks.firstRowMs === undefined) marks.firstRowMs = t()
        if (state.rows >= 100 && marks.rows100Ms === undefined) marks.rows100Ms = t()
        if (state.rows >= 290) { marks.rowsAllMs = t(); marks.finalRows = state.rows; break }
        if (state.chooseWs || state.loading) {
          await app.evaluate(() => {
            for (const label of ['Choose workspace', 'Default workspace']) {
              const btn = Array.from(document.querySelectorAll('button,div')).find(b => b.innerText && b.innerText.trim() === label && b.getBoundingClientRect().width > 0 && b.getBoundingClientRect().width < 500)
              if (btn) { btn.click(); return }
            }
          })
        }
        if (marks.finalRows === undefined) marks['rows' + Math.min(state.rows, 289)] = undefined
        marks.lastSeenRows = state.rows
        await new Promise(r => setTimeout(r, 2000))
      }
      break
    }
  } catch { /* not up yet */ }
  await new Promise(r => setTimeout(r, 1500))
}
console.log(JSON.stringify({ ...marks }, null, 1))
process.exit(0)
