// A plugin's entry only arrives in a slot that is declared, and a slot that is
// drawn without being declared takes every place of the page down with it.
const assert = require('node:assert/strict')

const PANEL = 'conversation.session.panel.section'
const NOTIFICATIONS = 'settings.general.group.notifications.item'
const posted = []
const window = { webkit: { messageHandlers: { dshBridge: { postMessage: (text) => posted.push(JSON.parse(text)) } } } }
const ICON = 'settings.section.icon'
// Every element shows the same picture file, 16 by 12.
const body = { children: [], querySelectorAll: () => [], append: element => body.children.push(element) }
const document = {
  body,
  createElement: () => ({
    style: {},
    isConnected: true,
    setAttribute () {},
    querySelector: () => ({ localName: 'img', currentSrc: 'data:mine', getBoundingClientRect: () => ({ width: 16, height: 12 }) }),
    remove () { body.children.splice(body.children.indexOf(this), 1) },
    getContext: () => ({ drawImage () {} }),
    toDataURL () { return `data:image/png;base64,${this.width}x${this.height}` },
  }),
  addEventListener () {},
  removeEventListener () {},
}
class Image { async decode () { assert.equal(this.src, 'data:mine') } }
let changed
class MutationObserver { constructor (heard) { changed ??= heard } observe () {} disconnect () {} }

// The slot service, as far as a plugin and the page need it.
const declared = new Set(['gpui.bridge.outlet', 'settings.general.item'])
const entries = new Map()
const waiting = new Map()
let drawn
const slots = {
  entries: slot => entries.get(slot) ?? [],
  inject (slot, arrive) {
    if (declared.has(slot)) arrive()
    else waiting.set(slot, arrive)
  },
  register (options) {
    if (options.id === 'gpui.tool-views') drawn = options.children
    for (const slot of Object.keys(options.children ?? {})) {
      assert.ok(!declared.has(slot), `${slot} is declared twice`)
      declared.add(slot)
      waiting.get(slot)?.()
    }
    if (options.module) entries.set(options.name, [...slots.entries(options.name), { module: options.module, options }])
    return () => {}
  },
}
for (const name of [NOTIFICATIONS, PANEL, 'settings.general.item']) {
  slots.inject(name, () => slots.register({ name, id: 'row', module: 'dsh-mine' }))
}

slots.inject(ICON, () => slots.register({ name: ICON, id: 'mine', module: 'dsh-mine' }))
declared.add(ICON)
waiting.get(ICON)()

const services = { slots, sessions: {} }
const heard = new Map()
const ready = { get: name => services[name], on: (event, listener) => heard.set(event, listener) }
const start = new Function('window', 'document', 'MutationObserver', 'setTimeout', 'requestAnimationFrame', 'Image', `(${PAGE_TOOL_VIEWS})(undefined, [])`)
start(window, document, MutationObserver, () => 0, draw => draw(), Image)
window.__dshToolViews.adopt({ get: () => undefined, inject: (_, begin) => begin(ready) }, () => ({ memo: view => view, createElement () {} }))

const { slots: found } = posted.find(({ kind }) => kind === 'places')
assert.deepEqual([...found].sort(), [NOTIFICATIONS, 'settings.general.item', ICON])
for (const slot of [...found, 'conversation.composer.dock']) assert.ok(drawn[slot], `${slot} is not drawn`)
assert.equal(entries.get(PANEL)?.length, 1, 'a plugin adds its section to the session panel')

// The window gets one picture of an icon per state, and only when it changes.
const pictures = () => posted.filter(({ kind }) => kind === 'sectionIcon')
const settled = () => new Promise(resolve => { setImmediate(resolve) })
changed()
settled().then(async () => {
  const picture = { kind: 'sectionIcon', id: 'mine', width: 16, height: 12, png: '48x36' }
  assert.deepEqual(pictures(), [{ ...picture, active: false }, { ...picture, active: true }])
  changed()
  await settled()
  assert.equal(pictures().length, 2)
  entries.delete(ICON)
  heard.get('slots/changed')(ICON)
  assert.equal(body.children.length, 0, 'the seats go with the icon')
})
