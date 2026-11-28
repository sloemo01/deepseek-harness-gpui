const { createRequire } = require('module')
const requireOracle = createRequire('/Users/devin/repos/deepseek-harness/apps/web/package.json')
const { chromium } = requireOracle('playwright')
const fs = require('fs')
const http = require('http')
const path = require('path')

const dir = path.dirname(__filename)
const baseCss = fs.readFileSync('/Users/devin/dsh-main-35e0/rust/crates/client/web/src/browser_shell.css', 'utf8')
const fixedCss = fs.readFileSync('/Users/devin/dsh9-lane-webui-csp-inline-style-contract/rust/crates/client/web/src/browser_shell.css', 'utf8')
fs.writeFileSync(path.join(dir, 'shell-fixed.css'), fixedCss)
const csp = "default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self'; img-src 'self' data: blob:; font-src 'self' data:; connect-src 'self' ws: wss:"
const body = `<div id="root"><div class="dsh-wasm-root"><div class="af-frame"><div class="af-sidebarCol"><nav>Default workspace</nav></div><div class="af-centerCol"><div class="af-mainPanel"><div class="cr-root" data-phase="hero"><div class="cr-body"><div class="cr-scrollBody"><div class="cr-composerSeat"><h1>What can I help you with?</h1><button>New chat</button></div></div></div></div></div></div></div></div>`
fs.writeFileSync(path.join(dir, 'baseline-csp-repro.html'), `<!doctype html><html><head><meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="${csp}"><style>${baseCss}</style></head><body>${body}</body></html>`)
fs.writeFileSync(path.join(dir, 'fixed-csp.html'), `<!doctype html><html><head><meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="${csp}"><link rel="stylesheet" href="./shell-fixed.css"></head><body>${body}</body></html>`)

async function probe(browser, name) {
  const page = await browser.newPage({ viewport: { width: 1280, height: 800 } })
  const consoleMessages = []
  page.on('console', message => consoleMessages.push({ type: message.type(), text: message.text() }))
  await page.goto(`http://127.0.0.1:48765/${name}.html`, { waitUntil: 'load' })
  const facts = await page.evaluate(() => {
    const frame = document.querySelector('.af-frame')
    const root = document.querySelector('.dsh-wasm-root')
    const sidebar = document.querySelector('.af-sidebarCol')
    const style = getComputedStyle(frame)
    return {
      bodyText: document.body.innerText,
      frameDisplay: style.display,
      frameGridTemplateColumns: style.gridTemplateColumns,
      rootHeight: root.getBoundingClientRect().height,
      sidebarWidth: sidebar.getBoundingClientRect().width,
      frameWidth: frame.getBoundingClientRect().width,
      frameHeight: frame.getBoundingClientRect().height,
      inlineStyleElements: document.querySelectorAll('style').length,
      inlineStyleAttributes: document.querySelectorAll('[style]').length,
    }
  })
  await page.screenshot({ path: path.join(dir, `${name}.png`), fullPage: true })
  await page.close()
  return { facts, consoleMessages }
}

;(async () => {
  const server = http.createServer((request, response) => {
    const name = request.url === '/' ? '/fixed-csp.html' : request.url.split('?')[0]
    const file = path.join(dir, decodeURIComponent(name))
    if (!file.startsWith(dir) || !fs.existsSync(file) || fs.statSync(file).isDirectory()) {
      response.writeHead(404).end('not found')
      return
    }
    response.writeHead(200, { 'content-type': file.endsWith('.css') ? 'text/css; charset=utf-8' : 'text/html; charset=utf-8' })
    fs.createReadStream(file).pipe(response)
  })
  await new Promise(resolve => server.listen(48765, '127.0.0.1', resolve))
  const browser = await chromium.launch({ headless: true, executablePath: '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome' })
  const result = {
    viewport: { width: 1280, height: 800 },
    browser: 'Google Chrome executable via Playwright',
    baseline: await probe(browser, 'baseline-csp-repro'),
    fixed: await probe(browser, 'fixed-csp'),
  }
  await browser.close()
  server.close()
  fs.writeFileSync(path.join(dir, 'csp-browser-probe.json'), JSON.stringify(result, null, 2))
  console.log(JSON.stringify(result, null, 2))
})().catch(error => { console.error(error); process.exit(1) })
