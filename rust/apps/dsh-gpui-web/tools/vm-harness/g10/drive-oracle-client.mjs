import { writeFileSync } from 'node:fs'
import { createRequire } from 'node:module'

const require = createRequire('/Users/devin/repos/deepseek-harness-gpui/package.json')
const { chromium } = require('/Users/devin/repos/deepseek-harness-gpui/node_modules/.pnpm/playwright@1.61.1/node_modules/playwright')

const [url, prompt, waitMsText, shotPath, probePath, approval = 'none'] = process.argv.slice(2)
const waitMs = Number(waitMsText)
const browser = await chromium.launch({
  headless: true,
  executablePath: '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
  args: ['--no-first-run', '--disable-gpu'],
})
const status = { promptSent: false, approvalSeen: false, approvalClicked: false, probe: false }
try {
  const page = await browser.newPage({ viewport: { width: 1440, height: 900 } })
  await page.goto(url, { waitUntil: 'domcontentloaded', timeout: 20000 })
  await page.waitForTimeout(4500)
  const continueButton = page.getByRole('button', { name: 'Continue', exact: true })
  if (await continueButton.isVisible().catch(() => false)) {
    await continueButton.click().catch(() => undefined)
    await page.waitForTimeout(700)
  }
  const input = page.locator('[data-composer-input][contenteditable="true"]').first()
  await input.waitFor({ timeout: 15000 })
  await input.click()
  await input.fill(prompt)
  await input.press('Enter')
  status.promptSent = true
  if (approval !== 'none') {
    const panel = page.locator('[data-approval-key]')
    try {
      await panel.waitFor({ timeout: Math.max(10000, waitMs - 2000) })
      status.approvalSeen = true
      await panel.getByRole('button', { name: approval === 'allow' ? 'Allow once' : 'Reject', exact: true }).click()
      status.approvalClicked = true
    } catch (error) {
      status.approvalError = String(error instanceof Error ? error.message : error).slice(0, 300)
    }
  }
  await page.waitForTimeout(waitMs)
  try {
    const completed = page.getByText(/^Completed in /).first()
    if (await completed.count()) {
      await completed.click({ timeout: 1500 })
      await page.waitForTimeout(700)
      status.expanded = true
    }
  } catch (error) {
    status.expandError = String(error instanceof Error ? error.message : error).slice(0, 200)
  }
  const payload = await page.locator('#g10-client-probe').textContent().catch(() => null)
  if (payload) {
    writeFileSync(probePath, payload)
    status.probe = true
  }
  await page.screenshot({ path: shotPath, fullPage: false })
} catch (error) {
  status.error = String(error instanceof Error ? error.stack || error.message : error).slice(0, 1000)
} finally {
  writeFileSync(`${shotPath}.status.json`, JSON.stringify(status))
  await browser.close()
}
