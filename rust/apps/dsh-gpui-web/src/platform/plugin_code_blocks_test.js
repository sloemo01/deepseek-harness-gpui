// The page's bridge claims the pointer for all of an element, also where the
// window has scrolled it out of the chat. It passes over an element of the body
// that is marked as a seat.
const assert = require('node:assert/strict')

class Element {
  constructor (name) {
    Object.assign(this, { nodeName: name.toUpperCase(), style: {}, attributes: {}, children: [], isConnected: true })
    const names = () => (this.attributes.class ?? '').split(' ').filter(Boolean)
    this.classList = {
      contains: name => names().includes(name),
      toggle: (name, on) => { this.attributes.class = [...names().filter(other => other !== name), ...on ? [name] : []].join(' ') },
    }
  }

  setAttribute (name, value) { this.attributes[name] = value }
  removeAttribute (name) { delete this.attributes[name] }
  append (...nodes) { for (const node of nodes) if (node instanceof Element) { node.parentNode = this; this.children.push(node) } }
  querySelectorAll () { return this.children.flatMap(child => [child, ...child.querySelectorAll()]) }
  querySelector () { return null }
  getBoundingClientRect () { return { x: 0, y: 0, top: 0, bottom: 100, width: 100, height: 100 } }
  get offsetParent () { return this.style.position === 'fixed' ? null : this.parentNode }
}

const document = { body: new Element('body'), createElement: name => new Element(name) }
const window = {}
let views
class Observer {
  constructor (changed) { this.changed = changed }
  observe () { views = this.changed }
  unobserve () {}
}
const run = new Function('window', 'document', 'Node', 'ResizeObserver', 'MutationObserver', 'getComputedStyle', 'setTimeout', `(${PAGE_CODE_BLOCKS})()`)
let queue = []
run(window, document, { TEXT_NODE: 3 }, Observer, Observer, ({ style }) => ({ position: 'static', visibility: 'visible', display: 'block', ...style }), (task) => queue.push(task))
const settle = () => { views(); for (const task of queue.splice(0)) task() }

let card
window.__dshToolViews = { changed () {}, show: (key, flow, data, ready) => { card = flow; ready() } }
window.__dshCodeBlocks.update({
  renamed: [],
  dropped: [],
  written: [['reply', false, [[3, 'demo', 'text']]]],
  tools: [['call', { callId: 'c1' }]],
  seats: [['call', 0, [0, -40, 100, 100], [0, 0, 100, 60], []]],
})
settle()
const claimed = () => document.body.children.map(row =>
  !(row.classList.contains('dsh-plugin-shared-surface') && row.attributes['data-plugin-hit'] === 'seat'))
assert.deepEqual(claimed(), [false, false])

// A window of the plugin's own, over the page, is not in the card.
const popup = new Element('div')
popup.style.position = 'fixed'
card.append(popup)
settle()
assert.deepEqual(claimed(), [false, true])
popup.style.visibility = 'hidden'
settle()
assert.deepEqual(claimed(), [false, false])
