// Run by `node -e` with `PAGE_FULL`, the page script, as a string.
const assert = require('node:assert/strict')
const vm = require('node:vm')

// A page of `width` pixels with these boxes: `control` and `text` ones, each
// `[left, top, right, bottom]`.
const open = (width, boxes) => {
  const said = []
  const waiting = []
  const inside = ([left, top, right, bottom], x, y) => x >= left && x < right && y >= top && y < bottom
  const element = (box) => ({
    closest: (names) => (names.startsWith('svg') ? null : box?.kind === 'control' ? {} : null),
    childNodes: box?.kind === 'text' ? [{ nodeType: 3, data: 'words', at: box.at }] : [],
  })
  const root = { dataset: { platform: 'darwin' }, append () {} }
  const listeners = {}
  let changed
  const page = vm.createContext({
    innerWidth: width,
    addEventListener: (name, listener) => { listeners[name] = listener },
    matchMedia: () => ({ matches: width < 768, addEventListener () {} }),
    MutationObserver: class { constructor (call) { this.call = call } observe (at) { if (at !== root) changed = this.call } },
    setTimeout: (call) => { waiting.push(call); return waiting.length },
    document: {
      documentElement: root,
      createElement: () => ({}),
      createRange: () => ({
        selectNodeContents (node) { this.node = node },
        getClientRects () { const [left, top, right, bottom] = this.node.at; return [{ left, top, right, bottom }] },
      }),
      elementFromPoint: (x, y) => element(boxes.findLast((box) => inside(box.at, x, y))),
    },
  })
  page.window = page
  page.webkit = { messageHandlers: { dshBridge: { postMessage: (text) => said.push(JSON.parse(text)) } } }
  vm.runInContext(`(${PAGE_FULL})(false)`, page)
  const settle = () => { while (waiting.length > 0) waiting.shift()() }
  settle()
  return { said: () => said.splice(0).map(({ kind, left }) => [kind, left]), change () { changed(); settle() } }
}
const control = (...at) => ({ kind: 'control', at })
const text = (...at) => ({ kind: 'text', at })

// Nothing there: the button has its own place, also over words.
assert.deepEqual(open(390, []).said(), [['corner', 12]])
assert.deepEqual(open(390, [text(0, 0, 200, 40)]).said(), [['corner', 12]])

// A control there: the next place clear of controls and words, with a gap.
assert.deepEqual(open(390, [control(8, 5, 36, 33)]).said(), [['corner', 40]])
assert.deepEqual(open(390, [control(8, 5, 36, 33), text(43, 2, 116, 22)]).said(), [['corner', 120]])

// It stays there while the page changes, and goes back once its own is free.
const boxes = [control(28, 19, 60, 51)]
const page = open(390, boxes)
assert.deepEqual(page.said(), [['corner', 64]])
boxes.push(text(60, 0, 120, 40))
page.change()
assert.deepEqual(page.said(), [])
boxes.push(control(60, 0, 120, 40))
page.change()
assert.deepEqual(page.said(), [['corner', 124]])
boxes.length = 0
page.change()
assert.deepEqual(page.said(), [['corner', 12]])

// No room at all, and a page that is not a phone's.
assert.deepEqual(open(390, [control(0, 0, 390, 60)]).said(), [['corner', 12]])
assert.deepEqual(open(1200, [control(8, 5, 36, 33)]).said(), [['corner', 12]])
