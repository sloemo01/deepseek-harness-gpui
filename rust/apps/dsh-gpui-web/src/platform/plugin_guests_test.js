// Runs plugin_guests.js, given as PAGE_GUESTS, with a stand-in for the page.
const assert = require('node:assert/strict')
const tick = () => new Promise(resolve => setTimeout(resolve))

const sent = []
const box = (left, top, width, height) => ({ left, top, right: left + width, bottom: top + height })
class HTMLElement extends EventTarget {
  constructor (name = 'div', at = box(0, 0, 0, 0), style = {}) {
    super()
    Object.assign(this, { name, at, style, parentElement: null, children: [], attributes: {} })
  }

  get isConnected () { return this === body || (this.parentElement?.isConnected ?? false) }
  contains (other) { return other === this || (other?.parentElement != null && this.contains(other.parentElement)) }
  checkVisibility () { return this.isConnected && this.shown !== false }
  getBoundingClientRect () { return this.at }
  setAttribute (name, value) { this.attributes[name] = value }
  getAttribute (name) { return this.attributes[name] ?? null }
  append (child) {
    child.parentElement = this
    this.children.push(child)
    if (this.isConnected) child.walk(node => node.connectedCallback?.())
  }

  remove () {
    const { parentElement } = this
    parentElement.children.splice(parentElement.children.indexOf(this), 1)
    this.parentElement = null
    this.walk(node => node.disconnectedCallback?.())
  }

  walk (visit) { visit(this); for (const child of this.children) child.walk(visit) }
}
const body = new HTMLElement('body', box(0, 0, 1000, 800))
const kinds = new Map()
class Document {
  createElement (name) { return kinds.has(name) ? new (kinds.get(name))(name) : new HTMLElement(name) }
  elementFromPoint (x, y) {
    let found = null
    body.walk((node) => { if (x >= node.at.left && x < node.at.right && y >= node.at.top && y < node.at.bottom) found = node })
    return found
  }

  querySelectorAll () { return [] }
}
const document = Object.assign(new Document(), { body })
const frames = []
class Observer { observe () {} unobserve () {} disconnect () {} }
const window = Object.assign(new EventTarget(), { webkit: { messageHandlers: { dshBridge: { postMessage: text => sent.push(JSON.parse(text)) } } } })
const page = {
  window, document, Document, HTMLElement,
  customElements: { define: (name, kind) => kinds.set(name, kind) },
  MutationObserver: Observer, ResizeObserver: Observer,
  requestAnimationFrame: act => frames.push(act),
  getComputedStyle: node => ({ backgroundColor: 'rgba(0, 0, 0, 0)', backgroundImage: 'none', overflow: 'visible', borderTopLeftRadius: '0px', pointerEvents: 'auto', ...node.style }),
  innerWidth: 1000, innerHeight: 800,
  KeyboardEvent: class extends Event { constructor (name, { bubbles, cancelable, composed, ...facts }) { super(name, { bubbles, cancelable, composed }); Object.assign(this, facts) } },
}
new Function(...Object.keys(page), `(${PAGE_GUESTS})()`)(...Object.values(page))
const measured = () => { for (const act of frames.splice(0)) act(); return sent.splice(0) }

const main = async () => {
  // The Browser tab's package alone sees the bridge, while it starts.
  assert.equal('dshDesktop' in window, false)
  window.__dshGuests.lend()
  const { browser, protocolVersion } = window.dshDesktop
  assert.equal(protocolVersion, 1)
  await tick()
  assert.equal('dshDesktop' in window, false)

  const { lease } = await browser.acquire('workspace')
  const opened = []
  browser.onOpenRequested(lease, url => opened.push(url))
  const tag = document.createElement('webview')
  tag.setAttribute('name', lease)
  tag.at = box(600, 100, 400, 700)
  const heard = []
  for (const name of ['dom-ready', 'did-start-navigation', 'did-navigate', 'did-navigate-in-page', 'page-title-updated', 'did-stop-loading', 'did-fail-load', 'render-process-gone']) {
    tag.addEventListener(name, event => heard.push(event.errorCode === undefined ? name : `${name} ${event.errorCode}`))
  }
  assert.deepEqual(sent, [])
  const side = new HTMLElement('div', box(600, 0, 400, 600), { overflow: 'hidden' })
  body.append(side)
  side.append(tag)
  assert.deepEqual(sent.splice(0), [{ kind: 'guestOpen', lease, workspace: 'workspace' }])
  await tick()
  assert.deepEqual(heard.splice(0), ['dom-ready'])
  // Only what its container lets through.
  assert.deepEqual(measured(), [{ kind: 'guestPlace', lease, at: [600, 100, 400, 500], covers: [], passive: false }])
  assert.deepEqual(measured(), [], 'nothing moved')

  // A menu in a container that is as large as the window.
  const portal = new HTMLElement('div', box(0, 0, 0, 0))
  const menu = new HTMLElement('div', box(500, 200, 200, 100), { backgroundColor: 'rgb(1, 2, 3)', borderTopLeftRadius: '12px' })
  body.append(portal)
  portal.append(menu)
  assert.deepEqual(measured()[0].covers, [[600, 200, 100, 100, 12]])
  portal.remove()
  tag.style.pointerEvents = 'none'
  assert.deepEqual(measured()[0], { kind: 'guestPlace', lease, at: [600, 100, 400, 500], covers: [], passive: true })
  tag.style.pointerEvents = 'auto'
  tag.shown = false
  assert.equal(measured()[0].at, null)

  const loaded = tag.loadURL('https://example.com/')
  assert.equal(tag.isLoading(), true)
  assert.deepEqual(sent.splice(0), [{ kind: 'guestGo', lease, url: 'https://example.com/' }])
  const facts = { url: 'https://example.com/', title: '', back: false, forward: false }
  window.__dshGuest(lease, { ...facts, loading: true })
  assert.deepEqual([heard.splice(0), tag.getURL()], [['did-start-navigation'], ''], 'the page is not there yet')
  window.__dshGuest(lease, { ...facts, loading: true, title: 'Example' })
  window.__dshGuest(lease, { ...facts, loading: false, title: 'Example', back: true })
  await loaded
  assert.deepEqual(heard.splice(0), ['did-navigate', 'page-title-updated', 'did-stop-loading'])
  assert.deepEqual([tag.getURL(), tag.getTitle(), tag.canGoBack(), tag.canGoForward(), tag.isLoading()], ['https://example.com/', 'Example', true, false, false])
  // A site that goes on without a load.
  window.__dshGuest(lease, { ...facts, moved: true, loading: false, url: 'https://example.com/#two', title: 'Two', back: true })
  assert.deepEqual([heard.splice(0), tag.getURL()], [['page-title-updated', 'did-navigate-in-page'], 'https://example.com/#two'])
  // The page's own shortcuts, pressed in the site.
  const rows = [{ binding: { code: 'KeyN', modifiers: ['alt', 'meta'] }, aria: 'x' }, { binding: null }, { binding: { code: 'KeyX', modifiers: ['meta'] }, aria: undefined }]
  window.__dshGuests.adopt({ inject: (_, start) => start({ get: () => ({ catalog: { getSnapshot: () => rows, subscribe: () => () => undefined } }) }) })
  assert.deepEqual(sent.splice(0), [{ kind: 'guestKeys', keys: ['KeyN+alt+meta'] }])
  const pressed = []
  tag.addEventListener('keydown', ({ code, metaKey, altKey, shiftKey }) => { pressed.push([code, metaKey, altKey, shiftKey]); document.activeElement = side })
  document.activeElement = body
  window.__dshGuestKey(lease, 'KeyN', ['alt', 'meta'])
  assert.deepEqual(pressed, [['KeyN', true, true, false]])
  measured()
  assert.deepEqual(measured().filter(({ kind }) => kind === 'guestLeave'), [{ kind: 'guestLeave' }])
  tag.goBack()
  assert.deepEqual(sent.splice(0), [{ kind: 'guestDo', lease, what: 'back' }])

  const failed = tag.loadURL('https://nowhere.example/')
  window.__dshGuest(lease, { ...facts, loading: true })
  window.__dshGuest(lease, { ...facts, loading: false, error: { code: -1003, description: 'no such host' } })
  await assert.rejects(failed, { code: -1003 })
  assert.equal(heard.splice(0).at(-1), 'did-fail-load -1003')

  window.__dshGuest(lease, { popup: 'https://example.com/new' })
  assert.deepEqual(opened, ['https://example.com/new'])
  window.__dshGuest(lease, { gone: true })
  assert.deepEqual(heard, ['render-process-gone'])

  sent.length = 0
  const late = tag.loadURL('https://example.com/late')
  tag.remove()
  await assert.rejects(late, { code: 'ERR_ABORTED' })
  assert.deepEqual(sent.at(-1), { kind: 'guestGone', lease })
  await browser.release(lease)
}
main().catch((error) => { console.error(error); process.exit(1) })
