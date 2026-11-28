#!/usr/bin/env node
/* Headless Chrome CDP capture harness for the Rust WebUI runtime lane. */
import { spawn } from 'node:child_process';
import { writeFileSync } from 'node:fs';

const [url, outPrefix] = process.argv.slice(2);
if (!url || !outPrefix) {
  console.error('usage: cdp_capture.mjs <url> <out-prefix>');
  process.exit(2);
}

const chrome = spawn('/Applications/Google Chrome.app/Contents/MacOS/Google Chrome', [
  '--headless=new',
  '--disable-gpu',
  '--no-first-run',
  '--no-default-browser-check',
  '--user-data-dir=/tmp/dsh9-webui-chrome-profile',
  '--window-size=1440,900',
  '--remote-debugging-port=0',
  'about:blank',
], { stdio: ['ignore', 'pipe', 'pipe'] });

const chromeErrors = [];
let browserWs = null;
chrome.stderr.on('data', (chunk) => {
  const text = chunk.toString();
  chromeErrors.push(text);
  const match = text.match(/DevTools listening on (ws:\/\/\S+)/);
  if (match) browserWs = match[1];
});

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
for (let i = 0; i < 100 && !browserWs; i++) await sleep(50);
if (!browserWs) {
  console.error('Chrome did not publish a DevTools websocket');
  console.error(chromeErrors.join(''));
  chrome.kill('SIGKILL');
  process.exit(1);
}
const port = new URL(browserWs).port;

async function json(path, method = 'GET') {
  const response = await fetch(`http://127.0.0.1:${port}${path}`, { method });
  if (!response.ok) throw new Error(`${path}: ${response.status}`);
  return response.json();
}

const target = await json(`/json/new?${encodeURIComponent(url)}`, 'PUT');
const ws = new WebSocket(target.webSocketDebuggerUrl);
await new Promise((resolve, reject) => {
  ws.onopen = resolve;
  ws.onerror = reject;
});

let nextId = 1;
const pending = new Map();
const events = [];
const consoleEntries = [];
const exceptions = [];
const network = [];
const failures = [];
ws.onmessage = (message) => {
  const data = JSON.parse(message.data);
  if (data.id && pending.has(data.id)) {
    const { resolve, reject } = pending.get(data.id);
    pending.delete(data.id);
    if (data.error) reject(new Error(JSON.stringify(data.error)));
    else resolve(data.result);
    return;
  }
  events.push(data);
  if (data.method === 'Runtime.consoleAPICalled') {
    consoleEntries.push({
      type: data.params.type,
      text: data.params.args.map((arg) => arg.value ?? arg.description ?? '').join(' '),
    });
  } else if (data.method === 'Runtime.exceptionThrown') {
    exceptions.push(data.params.exceptionDetails);
  } else if (data.method === 'Network.requestWillBeSent') {
    network.push({ id: data.params.requestId, url: data.params.request.url, method: data.params.request.method, type: data.params.type });
  } else if (data.method === 'Network.responseReceived') {
    const row = network.find((entry) => entry.id === data.params.requestId);
    if (row) { row.status = data.params.response.status; row.mimeType = data.params.response.mimeType; }
  } else if (data.method === 'Network.loadingFailed') {
    failures.push({ id: data.params.requestId, errorText: data.params.errorText, type: data.params.type });
  }
};

function send(method, params = {}) {
  const id = nextId++;
  ws.send(JSON.stringify({ id, method, params }));
  return new Promise((resolve, reject) => pending.set(id, { resolve, reject }));
}

async function evaluate(expression) {
  const result = await send('Runtime.evaluate', { expression, returnByValue: true, awaitPromise: true });
  if (result.exceptionDetails) throw new Error(JSON.stringify(result.exceptionDetails));
  return result.result.value;
}

async function shot(name) {
  const shot = await send('Page.captureScreenshot', { format: 'png', captureBeyondViewport: false });
  writeFileSync(`${outPrefix}-${name}.png`, Buffer.from(shot.data, 'base64'));
}

await send('Runtime.enable');
await send('Page.enable');
await send('Network.enable');
await send('Emulation.setDeviceMetricsOverride', { width: 1440, height: 900, deviceScaleFactor: 1, mobile: false });
await sleep(4500);

const probeExpression = `(() => {
  const rect = (selector) => {
    const node = document.querySelector(selector);
    if (!node) return null;
    const r = node.getBoundingClientRect();
    const cs = getComputedStyle(node);
    return {x:r.x,y:r.y,width:r.width,height:r.height,display:cs.display,position:cs.position,fontSize:cs.fontSize,lineHeight:cs.lineHeight,color:cs.color,background:cs.backgroundColor};
  };
  const text = document.body.innerText;
  return {
    title: document.title,
    url: location.href,
    lang: document.documentElement.lang,
    text,
    styleTags: document.querySelectorAll('style').length,
    inlineStyledElements: document.querySelectorAll('[style]').length,
    scripts: [...document.scripts].map((s) => s.getAttribute('src')).filter(Boolean),
    stylesheets: [...document.querySelectorAll('link[rel="stylesheet"]')].map((s) => s.getAttribute('href')),
    selectors: Object.fromEntries(['.af-frame','.sb-root','.hs-workspace','.ib-card','.wr-projectRow','.wr-sessionRow','.dsh-connection-banner','.sb-settingsArea','.af-rightbarCol','.tm-column'].map((s) => [s, rect(s)])),
    counts: {
      workspaceRows: document.querySelectorAll('.wr-projectRow').length,
      sessionRows: document.querySelectorAll('.wr-sessionRow').length,
      transcriptRows: document.querySelectorAll('.tm-userRow,.tm-assistantRow').length,
      menuItems: document.querySelectorAll('[role="menuitem"]').length,
      buttons: document.querySelectorAll('button').length,
    },
    visibleCopy: {
      settings: text.includes('Settings'),
      terminal: text.includes('Terminal'),
      files: text.includes('Files'),
      defaultWorkspace: text.includes('Default workspace'),
      hero: text.includes('Into the Unknown'),
    }
  };
})()`;

const shell = await evaluate(probeExpression);
await shot('shell');

await evaluate(`document.querySelector('.hs-workspace')?.click()`);
await sleep(500);
const workspaceMenu = await evaluate(`(() => ({open:!!document.querySelector('[data-menu="workspace"]'),items:[...document.querySelectorAll('[data-menu="workspace"] [role="menuitem"]')].map((n)=>n.textContent),rect:(()=>{const n=document.querySelector('[data-menu="workspace"]');if(!n)return null;const r=n.getBoundingClientRect();return {x:r.x,y:r.y,width:r.width,height:r.height,position:getComputedStyle(n).position}})()}))()`);
await shot('workspace-menu');

// Attempt to open the directory picker through its product menu item.
await evaluate(`[...document.querySelectorAll('[data-menu="workspace"] [role="menuitem"]')].at(-1)?.click()`);
await sleep(1200);
const directoryPicker = await evaluate(`(() => ({dialog:!!document.querySelector('.dp-dialog'),error:document.querySelector('.dp-error')?.textContent ?? null,body:document.body.innerText}))()`);
await shot('workspace-picker');

// Model/preset/permission menus are exercised as shell runtime surfaces even when catalogs are unavailable.
for (const [name, selector] of [['model-menu','.ms-trigger'],['preset-menu','.ap-seat'],['permission-menu','.ps-trigger']]) {
  await evaluate(`document.querySelector('${selector}')?.click()`);
  await sleep(300);
  await shot(name);
  await evaluate(`document.body.click()`);
  await sleep(100);
}

// Try a prompt only after a session exists; record the visible failure rather than hiding it.
await evaluate(`(() => { const input=document.querySelector('[data-composer-input]'); if(input){ input.textContent='hello'; input.dispatchEvent(new InputEvent('input',{bubbles:true})); }})()`);
await evaluate(`document.querySelector('.ib-primary')?.click()`);
await sleep(1500);
const promptProbe = await evaluate(probeExpression);
await shot('prompt-attempt');

const summary = {
  capturedAt: new Date().toISOString(),
  viewport: { width: 1440, height: 900, deviceScaleFactor: 1 },
  shell,
  workspaceMenu,
  directoryPicker,
  promptProbe,
  consoleEntries,
  exceptions,
  network,
  failures,
};
writeFileSync(`${outPrefix}-probe.json`, JSON.stringify(summary, null, 2));
ws.close();
chrome.kill('SIGTERM');
await sleep(300);
if (!chrome.killed) chrome.kill('SIGKILL');
