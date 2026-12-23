// oracle_shot.mjs <url> <out.png> [settle_ms]
// Open the oracle web client at 1440x900 in Chrome, dismiss the first-run
// Preview Notice if shown, let plugins settle, then screenshot.
import { createRequire } from 'node:module'
const require = createRequire(process.env.PW_REQUIRE)
const { chromium } = require('playwright-core')

const [url, out, settle = '4000'] = process.argv.slice(2)
const browser = await chromium.launch({
  executablePath: '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
  headless: true,
})
try {
  const page = await browser.newPage({ viewport: { width: Number(process.env.VW||1440), height: Number(process.env.VH||900) }, deviceScaleFactor: 1 })
  await page.goto(url, { waitUntil: 'load' })
  await page.waitForSelector('[data-slot]', { timeout: 30000 }).catch(() => {})
  // The first-run Preview Notice mounts late (after plugins); poll for it.
  let dismissed = false
  for (let i = 0; i < 40 && !dismissed; i++) {
    const notice = page.locator('[role="dialog"] button:has-text("Continue")').first()
    if (await notice.isVisible().catch(() => false)) {
      await notice.click()
      dismissed = true
    } else {
      await page.waitForTimeout(250)
    }
  }
  console.log(dismissed ? 'dismissed preview notice' : 'no preview notice seen')
  await page.waitForTimeout(Number(settle))
  // DARWIN=1: apply the markers the oracle desktop preload sets on <html>
  // (preload-platform.ts), after services booted, then let CSS settle.
  if (process.env.DARWIN === '1') {
    await page.evaluate((fs) => {
      document.documentElement.dataset.platform = 'darwin'
      if (fs) document.documentElement.dataset.fullscreen = 'true'
    }, process.env.FULLSCREEN === '1')
    await page.waitForTimeout(800)
    console.log(JSON.stringify(await page.evaluate(() => {
      const cs = getComputedStyle(document.querySelector('[data-dsh-frame]') || document.documentElement)
      return ['--dsh-frame-top-clearance','--dsh-frame-overlay-top','--dsh-frame-chrome-top','--dsh-frame-leading-clearance'].map(v => v + '=' + cs.getPropertyValue(v).trim())
    })))
  }
  await page.screenshot({ path: out })
  const slots = await page.locator('[data-slot]').count()
  console.log(JSON.stringify({ out, slots, brand: await page.evaluate(() => getComputedStyle(document.body).getPropertyValue('--dsw-alias-brand-primary').trim()) }))
} finally {
  await browser.close()
}
