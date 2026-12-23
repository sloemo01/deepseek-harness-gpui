// Drive the GPUI WASM client in headless Chrome.
// usage: node wasm-drive.mjs <entry-url-file> <steps.json> <out-dir>
// steps: [{"click":[x,y]}, {"scroll":[x,y,dy]}, {"type":"hi"}, {"key":"Enter"}, {"wait":ms},
//         {"shot":"name"}, {"report":true}]  (report prints
//         window.dshGpui.report(); coordinates in CSS pixels of a 1388x868 page,
//         the native window's size)
// env: FRAME=darwin lays out as the macOS app; DUMP=1 saves every shaped
//      line to <out-dir>/lines.txt; WIDTH/HEIGHT change the page size;
//      STACK=1 prints page errors with their stack; NOW=<ms> fixes Date
//      (the frozen store's snapshot time);
//      RENDERER=webgl2 draws with the WebGL2 renderer, wgpu-gl with wgpu on
//      WebGL2; by default wgpu draws (WebGPU, else WebGL2 through wgpu) and
//      the run fails if it does not start.
//      PLAYWRIGHT_REQUIRE is the directory playwright-core resolves from
//      (default: this file's directory, so `npm install playwright-core`
//      beside it works); CHROME is the browser executable.
import { createRequire } from 'node:module'
import { readFileSync, mkdirSync, writeFileSync } from 'node:fs'

const require = createRequire(
  process.env.PLAYWRIGHT_REQUIRE ?? new URL('./package.json', import.meta.url),
)
const { chromium } = require('playwright-core')

const [entryFile, stepsFile, outDir] = process.argv.slice(2)
const entry = readFileSync(entryFile, 'utf8').trim()
const steps = JSON.parse(readFileSync(stepsFile, 'utf8'))
mkdirSync(outDir, { recursive: true })

const context = await chromium.launchPersistentContext(
  process.env.CHROME_PROFILE ?? '/tmp/dsh-wasm-chrome-profile',
  {
    executablePath: process.env.CHROME ?? '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
    headless: true,
    viewport: { width: Number(process.env.WIDTH ?? 1388), height: Number(process.env.HEIGHT ?? 868) },
    deviceScaleFactor: 2,
    colorScheme: process.env.SCHEME ?? 'dark',
    args: ['--use-angle=metal', '--enable-gpu', '--enable-unsafe-webgpu'],
  },
)
const page = context.pages()[0] ?? (await context.newPage())
page.on('pageerror', (error) =>
  console.log('pageerror:', process.env.STACK === '1' ? error.stack : error.message.slice(0, 300)),
)
const lines = []
page.on('console', (message) => {
  const text = message.text()
  if (text.startsWith('SHAPED\t')) lines.push(text)
  else if (text.startsWith('gpui renderer:')) {
    console.log(text)
    if (!text.startsWith('gpui renderer: drew ')) renderer = text
  }
})
let renderer = ''
await context.addInitScript(
  ([frame, dump, gpu]) => {
    try {
    if (gpu) localStorage.setItem('gpui-renderer', gpu)
    else localStorage.removeItem('gpui-renderer')
    if (frame) localStorage.setItem('dsh-dev-frame', frame)
    else localStorage.removeItem('dsh-dev-frame')
    if (dump) localStorage.setItem('dsh-dump-lines', '1')
    else localStorage.removeItem('dsh-dump-lines')
    } catch {}
  },
  [process.env.FRAME ?? '', process.env.DUMP === '1', process.env.RENDERER ?? ''],
)
// A frozen store pins Date to its snapshot time; timers and performance.now
// keep running, so animations are unaffected.
if (process.env.NOW) await context.clock.setFixedTime(Number(process.env.NOW))
await page.goto(entry, { waitUntil: 'load' })
const origin = new URL(entry).origin
await page.goto(`${origin}/gpui/`, { waitUntil: 'load' })
await page.waitForTimeout(4000)
if (process.env.RENDERER !== 'webgl2' && !renderer.startsWith('gpui renderer: wgpu ')) {
  console.log(`renderer ${process.env.RENDERER} did not start: ${renderer || 'no message'}`)
  await context.close()
  process.exit(1)
}
for (const step of steps) {
  if (step.click) await page.mouse.click(step.click[0], step.click[1])
  if (step.hover) await page.mouse.move(step.hover[0], step.hover[1])
  if (step.drag) {
    await page.mouse.move(step.drag[0], step.drag[1])
    await page.mouse.down()
    await page.mouse.move(step.drag[2], step.drag[3], { steps: 12 })
    await page.mouse.up()
  }
  if (step.scroll) { await page.mouse.move(step.scroll[0], step.scroll[1]); await page.mouse.wheel(0, step.scroll[2]) }
  if (step.type) await page.keyboard.type(step.type)
  if (step.key) await page.keyboard.press(step.key)
  if (step.wait) await page.waitForTimeout(step.wait)
  if (step.report) console.log('report', await page.evaluate(() => window.dshGpui?.report?.()))
  if (step.shot) {
    await page.waitForTimeout(400)
    await page.screenshot({ path: `${outDir}/${step.shot}.png` })
    console.log('shot', step.shot)
  }
}
if (process.env.DUMP === '1') writeFileSync(`${outDir}/lines.txt`, lines.join('\n') + '\n')
await context.close()
