// Fill the nvidia API key field from the environment without echoing it.
import { chromium } from 'playwright-core'

const key = process.env.NVIDIA_KEY
if (!key) { console.log('no key in env'); process.exit(1) }
const browser = await chromium.connectOverCDP('http://127.0.0.1:9222', { timeout: 15000 })
const pages = browser.contexts().flatMap(c => c.pages())
const app = pages.find(p => p.url().startsWith('dsh-app://'))
if (!app) { console.log('no app page'); process.exit(1) }
const result = await app.evaluate((value) => {
  const input = Array.from(document.querySelectorAll('input')).find(i => i.placeholder.includes('NVIDIA_A'))
  if (!input) return 'no nvidia key input'
  const setter = Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype, 'value').set
  setter.call(input, value)
  input.dispatchEvent(new Event('input', { bubbles: true }))
  input.dispatchEvent(new Event('change', { bubbles: true }))
  return 'filled len ' + value.length
}, key)
console.log(result)
await browser.close()
