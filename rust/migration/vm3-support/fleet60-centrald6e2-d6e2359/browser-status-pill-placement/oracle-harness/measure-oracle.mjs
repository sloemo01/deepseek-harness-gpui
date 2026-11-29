import { chromium } from '/Users/devin/repos/deepseek-harness/apps/web/node_modules/playwright/index.mjs'
import { mkdir, writeFile } from 'node:fs/promises'
import { join } from 'node:path'

const [baseUrl, outdir] = process.argv.slice(2)
if (!baseUrl || !outdir) throw new Error('usage: measure-oracle.mjs <url> <outdir>')
await mkdir(outdir, { recursive: true })
const browser = await chromium.launch({ headless: true, executablePath: '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome' })
const consoleMessages = []
function rectOf(r) { return { x:r.x, y:r.y, width:r.width, height:r.height, top:r.top, right:r.right, bottom:r.bottom, left:r.left } }
async function snapshotNode(node) {
  if (!node) return null
  return node.evaluate(el => {
    const rect = n => { if (!n) return null; const r=n.getBoundingClientRect(); return { x:r.x,y:r.y,width:r.width,height:r.height,top:r.top,right:r.right,bottom:r.bottom,left:r.left } }
    const st = n => { if (!n) return null; const cs=getComputedStyle(n); return Object.fromEntries(['display','position','right','bottom','left','top','padding','paddingRight','paddingLeft','paddingTop','paddingBottom','margin','backgroundColor','color','fontSize','fontWeight','lineHeight','borderRadius','borderWidth','overflow','flex','flexDirection','gap','width','height','zIndex'].map(k=>[k,cs[k]])) }
    return { tag:el.tagName.toLowerCase(), text:el.textContent, className:el.className, role:el.getAttribute('role'), rect:rect(el), computed:st(el) }
  })
}
async function measure(page, mode) {
  const dialog = page.locator('[role="dialog"]').first()
  await dialog.waitFor({ timeout: 10000 })
  const probe = await page.evaluate(() => {
    const dialog = document.querySelector('[role="dialog"]')
    const loading0 = [...document.querySelectorAll('[role="status"]')].find(el => el.textContent === 'Loading…')
    const truncated0 = [...document.querySelectorAll('[role="status"]')].find(el => el.textContent?.startsWith('Too many folders'))
    const error0 = document.querySelector('[role="alert"]')
    const content = (loading0 || truncated0 || error0)?.parentElement
    const miller = content?.firstElementChild
    const loading = loading0
    const truncated = truncated0
    const error = error0
    const rect = n => { if (!n) return null; const r=n.getBoundingClientRect(); return { x:r.x,y:r.y,width:r.width,height:r.height,top:r.top,right:r.right,bottom:r.bottom,left:r.left } }
    const st = n => { if (!n) return null; const cs=getComputedStyle(n); return Object.fromEntries(['display','position','right','bottom','left','top','padding','paddingRight','paddingLeft','paddingTop','paddingBottom','margin','backgroundColor','color','fontSize','fontWeight','lineHeight','borderRadius','borderWidth','overflow','flex','flexDirection','gap','width','height','zIndex'].map(k=>[k,cs[k]])) }
    const node = el => el ? { tag:el.tagName.toLowerCase(), text:el.textContent, className:String(el.className), role:el.getAttribute('role'), rect:rect(el), computed:st(el) } : null
    const cr=rect(content), lr=rect(loading)
    return {
      mode: window.__ORACLE_MODE__, viewport:{width:innerWidth,height:innerHeight}, dialog:node(dialog), content:node(content), millerRow:node(miller), loading:node(loading), truncated:node(truncated), error:node(error),
      derived: lr && cr ? {
        loadingRightInset: cr.right-lr.right, loadingBottomInset: cr.bottom-lr.bottom,
        loadingInsideContent: lr.left>=cr.left && lr.right<=cr.right && lr.top>=cr.top && lr.bottom<=cr.bottom,
        loadingOverlapsMillerRow: rect(miller) ? !(lr.bottom<=rect(miller).top || lr.top>=rect(miller).bottom || lr.right<=rect(miller).left || lr.left>=rect(miller).right) : null,
      } : null,
    }
  })
  await page.screenshot({ path: join(outdir, `oracle-${mode}.png`), fullPage: true })
  return { ...probe, screenshot:`oracle-${mode}.png` }
}
const results=[]
{
  const page = await browser.newPage({ viewport:{width:1120,height:650}, deviceScaleFactor:1 })
  page.on('console', msg => consoleMessages.push({ mode:'loading', type:msg.type(), text:msg.text() }))
  page.on('pageerror', error => consoleMessages.push({ mode:'loading', type:'pageerror', text:String(error) }))
  await page.goto(`${baseUrl}?mode=loading`, { waitUntil:'domcontentloaded' })
  await page.waitForFunction(() => window.__SCAN_START !== undefined, { timeout: 10000 })
  const t0=Date.now()
  const sightings=[]
  for (const target of [80,180,290,350,600]) {
    const wait=t0+target-Date.now(); if (wait>0) await page.waitForTimeout(wait)
    const count=await page.locator('[role="status"]').filter({ hasText:'Loading…' }).count()
    sightings.push({ elapsedMs:Date.now()-t0, targetMs:target, loadingPillCount:count })
    if (target===180) await page.screenshot({ path:join(outdir,'oracle-loading-before-300ms.png'), fullPage:true })
  }
  await page.waitForTimeout(500)
  const loading=await measure(page,'loading')
  results.push({ ...loading, sightings, beforeScreenshot:'oracle-loading-before-300ms.png' })
  await page.close()
}
for (const mode of ['truncated','error']) {
  const page = await browser.newPage({ viewport:{width:1120,height:650}, deviceScaleFactor:1 })
  page.on('console', msg => consoleMessages.push({ mode, type:msg.type(), text:msg.text() }))
  page.on('pageerror', error => consoleMessages.push({ mode, type:'pageerror', text:String(error) }))
  await page.goto(`${baseUrl}?mode=${mode}`, { waitUntil:'domcontentloaded' })
  await page.waitForTimeout(500)
  results.push(await measure(page,mode))
  await page.close()
}
await browser.close()
await writeFile(join(outdir,'oracle-dom-measurements.json'), JSON.stringify({ measuredAt:new Date().toISOString(), baseUrl, results, consoleMessages },null,2))
console.log(JSON.stringify({ measured:results.length, outdir }))
