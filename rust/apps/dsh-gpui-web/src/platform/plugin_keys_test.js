// A clicked control gets the keyboard, and an unused Escape goes to the window.
const assert = require('node:assert/strict')

const start = (tellsEscape, webkit = true) => {
  const heard = {}
  const told = []
  const later = []
  const window = { webkit: { messageHandlers: { dshBridge: { postMessage: (text) => told.push(JSON.parse(text)) } } } }
  new Function('window', 'GestureEvent', 'addEventListener', 'setTimeout', `(${PAGE_KEYS})(${tellsEscape})`)(
    window, webkit ? class {} : undefined, (type, listener) => { heard[type] = listener }, (run) => later.push(run))
  return { heard, told, end: () => later.splice(0).forEach((run) => run()) }
}

// The first word of a selector's part that names the node decides.
const node = (kind, attributes = {}) => ({
  attributes: new Map(Object.entries(attributes)),
  hasAttribute (name) { return this.attributes.has(name) },
  setAttribute (name, value) { this.attributes.set(name, value) },
  removeAttribute (name) { this.attributes.delete(name) },
  matches (selector) {
    if (selector === ':disabled') return attributes.disabled !== undefined
    if (selector.includes('[tabindex]') && this.hasAttribute('tabindex')) return true
    if (selector.includes('[contenteditable]') && attributes.contenteditable !== undefined) return true
    const pressed = selector.match(/input:is\((.*?)\)/)?.[1]
    const names = selector.replace(/input:is\(.*?\)/, '').split(',').map((part) => part.trim())
    if (kind === 'input') return names.includes('input') || pressed?.includes(`[type=${attributes.type}]`) === true
    return names.includes(kind === 'a' && attributes.href ? 'a[href]' : kind)
  },
})
const press = (page, ...path) => {
  page.heard.mousedown({ button: 0, composedPath: () => [...path, {}] })
  const during = path.map((each) => each.attributes?.get('tabindex'))
  page.end()
  return during
}

{
  const page = start(false)
  for (const control of [node('button'), node('summary'), node('a', { href: '/x' }), node('input', { type: 'checkbox' })]) {
    assert.deepEqual(press(page, node('span'), control), [undefined, '0'], 'it can take the keyboard during the press')
    assert.equal(control.hasAttribute('tabindex'), false, 'and is as before afterwards')
  }
  const own = node('button', { tabindex: '-1' })
  assert.deepEqual(press(page, own), ['-1'])
  assert.equal(own.attributes.get('tabindex'), '-1', 'a value of the page stays')
  assert.deepEqual(press(page, node('button', { disabled: '' })), [undefined])
  assert.deepEqual(press(page, node('input', { type: 'text' }), node('button')), [undefined, undefined], 'a field takes it by itself')
  assert.deepEqual(press(page, node('div', { tabindex: '0' }), node('button')), ['0', undefined], 'so does what is nearer')
  assert.deepEqual(press(page, node('a')), [undefined], 'a link to nowhere takes none in Chromium either')
  const other = node('button')
  page.heard.mousedown({ button: 2, composedPath: () => [other] })
  assert.equal(other.hasAttribute('tabindex'), false)
  assert.equal(page.heard.keydown, undefined, 'the browser version hears Escape elsewhere')
}

{
  const page = start(true, false)
  assert.equal(page.heard.mousedown, undefined, 'Chromium needs no help')
  const key = (event) => page.heard.keydown({ key: 'Escape', defaultPrevented: false, repeat: false, ...event })
  key({})
  key({ repeat: true })
  assert.deepEqual(page.told, [{ kind: 'escape', held: false }, { kind: 'escape', held: true }])
  for (const used of [{ defaultPrevented: true }, { isComposing: true }, { key: 'a' }, { metaKey: true }, { shiftKey: true }]) key(used)
  assert.equal(page.told.length, 2, 'the page has used it, or it is another key')
}
