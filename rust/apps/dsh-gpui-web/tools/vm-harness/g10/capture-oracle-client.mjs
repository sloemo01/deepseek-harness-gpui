import { writeFileSync } from 'node:fs'
import { createRequire } from 'node:module'

const require = createRequire('/Users/devin/repos/deepseek-harness-gpui/package.json')
const { chromium } = require('/Users/devin/repos/deepseek-harness-gpui/node_modules/.pnpm/playwright@1.61.1/node_modules/playwright')

const [url, outJson, outShot, activate = 'settings'] = process.argv.slice(2)
const browser = await chromium.launch({
  headless: true,
  executablePath: '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
  args: ['--no-first-run', '--disable-gpu'],
})
try {
  const page = await browser.newPage({ viewport: { width: 1440, height: 900 } })
  await page.goto(url, { waitUntil: 'domcontentloaded', timeout: 20000 })
  await page.waitForTimeout(5000)
  const continueButton = page.getByRole('button', { name: 'Continue', exact: true })
  if (await continueButton.isVisible().catch(() => false)) {
    await continueButton.click().catch(() => undefined)
    await page.waitForTimeout(1000)
  }
  if (activate === 'settings') {
    try {
      const trigger = page.getByRole('button', { name: 'Account menu', exact: true, includeHidden: true })
      if (await trigger.isVisible().catch(() => false)) {
        await trigger.click()
        await page.getByRole('menuitem', { name: 'Settings', exact: true }).click({ timeout: 3000 })
      } else {
        await page.keyboard.press('Meta+Alt+,')
      }
    } catch {
      try { await page.keyboard.press('Meta+Alt+,') } catch {}
    }
    await page.waitForTimeout(6500)
    await page.mouse.click(360, 410).catch(() => undefined)
    await page.waitForTimeout(2500)
  } else if (activate === 'plugins') {
    try {
      await page.getByText('Plugins', { exact: true }).first().click({ timeout: 3000 })
    } catch {
      await page.mouse.click(70, 138).catch(() => undefined)
    }
    await page.waitForTimeout(6500)
  } else {
    await page.waitForTimeout(5000)
  }
  await page.evaluate(() => window.__g10ClientProbeCollect?.()).catch(() => undefined)
  await page.waitForTimeout(150)
  const payload = await page.locator('#g10-client-probe').textContent({ timeout: 3000 }).catch(() => null)
  if (payload) writeFileSync(outJson, payload)
  await page.screenshot({ path: outShot, fullPage: false })
  writeFileSync(`${outJson}.status`, JSON.stringify({ probe: payload !== null }))
} finally {
  await browser.close()
}
