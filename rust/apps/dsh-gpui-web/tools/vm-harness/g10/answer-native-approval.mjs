import { writeFileSync } from 'node:fs'
import { createRequire } from 'node:module'

const require = createRequire('/Users/devin/repos/deepseek-harness-gpui/package.json')
const { chromium } = require('/Users/devin/repos/deepseek-harness-gpui/node_modules/.pnpm/playwright@1.61.1/node_modules/playwright')

const [url, approval, statusPath] = process.argv.slice(2)
const status = { opened: false, sessionClicked: false, approvalSeen: false, approvalClicked: false }
const browser = await chromium.launch({
  headless: true,
  executablePath: '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
  args: ['--no-first-run', '--disable-gpu'],
})
try {
  const page = await browser.newPage({ viewport: { width: 1440, height: 900 } })
  await page.goto(url, { waitUntil: 'domcontentloaded', timeout: 20000 })
  status.opened = true
  await page.waitForTimeout(5000)
  const continueButton = page.getByRole('button', { name: 'Continue', exact: true })
  if (await continueButton.isVisible().catch(() => false)) {
    await continueButton.click().catch(() => undefined)
    await page.waitForTimeout(700)
  }
  const row = page.getByText('Run the scripted tool call').first()
  try {
    await row.click({ timeout: 8000 })
    status.sessionClicked = true
  } catch (error) {
    status.sessionError = String(error instanceof Error ? error.message : error).slice(0, 200)
  }
  const panel = page.locator('[data-approval-key]')
  await panel.waitFor({ timeout: 20000 })
  status.approvalSeen = true
  await page.waitForTimeout(1200)
  await panel.getByRole('button', { name: approval === 'allow' ? 'Allow once' : 'Reject', exact: true }).click()
  status.approvalClicked = true
  await page.waitForTimeout(2500)
} catch (error) {
  status.error = String(error instanceof Error ? error.stack || error.message : error).slice(0, 800)
} finally {
  writeFileSync(statusPath, JSON.stringify(status))
  await browser.close()
}
