// Drive the oracle Electron app over CDP (DevTools on 9222).
import { chromium } from 'playwright-core'

const browser = await chromium.connectOverCDP('http://127.0.0.1:9222', { timeout: 15000 })
const pages = browser.contexts().flatMap(c => c.pages())
const which = process.env.PAGE || 'app'
const app = pages.find(p => which === 'welcome' ? p.url().includes('renderer/welcome') : p.url().startsWith('dsh-app://'))
if (!app) {
  console.log('no app page; urls:', pages.map(p => p.url()).join(', '))
  process.exit(1)
}
const action = process.argv[2]
try {
  if (action === 'shot') {
    await app.screenshot({ path: process.argv[3], timeout: 10000 })
    console.log('shot saved')
  } else if (action === 'click-text') {
    await app.getByText(process.argv[3], { exact: false }).first().click({ timeout: 8000 })
    console.log('clicked:', process.argv[3])
  } else if (action === 'html') {
    console.log(await app.evaluate(() => document.body.innerText.slice(0, 1500)))
  } else if (action === 'type') {
    await app.keyboard.type(process.argv[3], { delay: 8 })
    console.log('typed')
  } else if (action === 'key') {
    await app.keyboard.press(process.argv[3])
    console.log('key pressed')
  } else if (action === 'click-xy') {
    await app.mouse.click(Number(process.argv[3]), Number(process.argv[4]))
    console.log('xy-clicked')
  } else if (action === 'js-click') {
    // Click the visible button bearing the exact text, bypassing actionability.
    console.log(JSON.stringify(await app.evaluate((wanted) => {
      const hit = Array.from(document.querySelectorAll('button')).find(b => b.innerText.trim() === wanted && b.getBoundingClientRect().width > 0)
      if (!hit) return 'no visible button: ' + wanted
      hit.click()
      return 'js-clicked: ' + wanted
    }, process.argv[3])))
  } else if (action === 'eval') {
    console.log(JSON.stringify(await app.evaluate(process.argv[3])))
  } else if (action === 'fill') {
    await app.locator(process.argv[3]).first().fill(process.argv[4], { timeout: 8000 })
    console.log('filled:', process.argv[3])
  }
} catch (error) {
  console.log('action error:', String(error).slice(0, 300))
}
await browser.close()
