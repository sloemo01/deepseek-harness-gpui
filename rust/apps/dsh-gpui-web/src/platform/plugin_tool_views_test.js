// A plugin's entry only arrives in a slot that is declared, and a slot that is
// drawn without being declared takes every place of the page down with it.
const assert = require('node:assert/strict')

const PANEL = 'conversation.session.panel.section'
const NOTIFICATIONS = 'settings.general.group.notifications.item'
const posted = []
const window = { webkit: { messageHandlers: { dshBridge: { postMessage: (text) => posted.push(JSON.parse(text)) } } } }
const ICON = 'settings.section.icon'
// Every element shows the same picture file, 16 by 12.
const body = { children: [], querySelectorAll: () => surfaces, append: element => body.children.push(element) }
let surfaces = []
let tile
let strokes = []
globalThis.getComputedStyle = element => element.look
const document = {
  body,
  createElement: () => ({
    style: {},
    isConnected: true,
    setAttribute () {},
    getAttribute () { return this.name },
    querySelector: () => ({ localName: 'img', currentSrc: 'data:mine', parentElement: tile, getBoundingClientRect: () => ({ left: 5, top: 7, width: 16, height: 12 }) }),
    remove () { body.children.splice(body.children.indexOf(this), 1) },
    getContext: () => ({
      scale () {},
      beginPath () {},
      fill () { strokes.push(this.fillStyle) },
      roundRect: (...box) => strokes.push(box),
      drawImage: (_, ...box) => strokes.push(box),
    }),
    getBoundingClientRect: () => ({ width: 16, height: 12 }),
    selectNodeContents () {},
    toDataURL () { return `data:image/png;base64,${this.width}x${this.height}` },
  }),
  createRange: () => document.createElement('range'),
  addEventListener () {},
  removeEventListener () {},
}
class Image { async decode () { assert.equal(this.src, 'data:mine') } }
let changed
let moved
class MutationObserver { constructor (heard) { changed === undefined ? changed = heard : moved = heard } observe () {} disconnect () {} }

// The slot service, as far as a plugin and the page need it.
const declared = new Set(['gpui.bridge.outlet', 'settings.general.item', 'sidebar.workspaces.header.action'])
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
window.__dshToolViews.adopt({ get: () => undefined, inject: (_, begin) => begin(ready) }, () => ({ memo: view => view, createElement () {}, Component: class {} }))

const { slots: found } = posted.find(({ kind }) => kind === 'places')
assert.deepEqual([...found].sort(), [NOTIFICATIONS, 'settings.general.item', ICON])
for (const slot of [...found, 'conversation.composer.dock']) assert.ok(drawn[slot], `${slot} is not drawn`)
assert.equal(entries.get(PANEL)?.length, 1, 'a plugin adds its section to the session panel')

// A button beside "Add workspace" hands its folder to the window, one at a time.
const HEADER = 'sidebar.workspaces.header.action'
assert.ok(drawn[HEADER], 'the page draws the place that the workspace list declares')
const header = window.__dshToolViews.headerOwner
const folders = () => posted.filter(({ kind }) => kind === 'addWorkspace')
assert.equal(header().busy, false)
const first = header().addWorkspace('/tmp/x')
assert.equal(header().busy, true)
header().addWorkspace('/tmp/y').then(added => { assert.equal(added, false) })
assert.deepEqual(folders(), [{ kind: 'addWorkspace', path: '/tmp/x' }])
window.__dshToolViews.added(true)
assert.equal(header().busy, false)
first.then(added => { assert.equal(added, true) })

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

  // And one of the icons in the left sidebar and on the Start page's cards.
  const latest = async () => { changed(); await settled(); return pictures().at(-1) }
  const launcher = Object.assign(document.createElement('div'), { name: 'sidebar-panel-icon:board' })
  surfaces = [launcher]
  moved()
  assert.deepEqual(await latest(), { ...picture, id: 'panel:board', active: false })
  // An icon on a tile of its own is pictured with it, again in the tile's new color.
  const clear = { look: { backgroundColor: 'rgba(0, 0, 0, 0)' }, getBoundingClientRect: () => ({ left: 3, top: 3, width: 20, height: 20 }) }
  for (const color of ['rgb(80, 25, 197)', 'color(srgb 1 0 0 / 0.5)']) {
    tile = { ...clear, parentElement: { look: { backgroundColor: color, borderTopLeftRadius: '5px' }, getBoundingClientRect: () => ({ left: 3, top: 3, width: 18, height: 18 }) } }
    strokes = []
    assert.deepEqual(await latest(), { ...picture, id: 'panel:board', active: false, width: 18, height: 18, png: '54x54' })
    assert.deepEqual(strokes, [[0, 0, 18, 18, 5], color, [2, 4, 16, 12]])
  }
  tile = clear
  assert.deepEqual(await latest(), { ...picture, id: 'panel:board', active: false }, 'a see-through box is no tile')
  tile = undefined
  surfaces = []
  launcher.isConnected = false
  moved()
  const Icon = () => {}
  const { cards } = window.__dshToolViews
  cards([{ id: 'bot', Icon, size: 26 }])
  assert.deepEqual(await latest(), { ...picture, id: 'card:bot', active: false })
  const [seat] = body.children
  cards([{ id: 'bot', Icon, size: 26 }])
  assert.deepEqual(body.children, [seat], 'the same icon keeps its seat')
  heard.get('slots/changed')(ICON)
  assert.equal(body.children.length, 1, 'other icons do not take it away')
  cards([])
  assert.equal(body.children.length, 0)
})
