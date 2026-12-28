// The window scrolls a page with a plugin's box in it. The box keeps the wheel
// only where it scrolls itself or handles it.
const assert = require('node:assert/strict')

const heard = []
class EventTarget { addEventListener (type) { heard.push(type) } }
const listeners = {}
const posted = []
const window = Object.assign(new EventTarget(), {
  webkit: { messageHandlers: { dshBridge: { postMessage: (text) => posted.push(JSON.parse(text)) } } },
  addEventListener: (type, heard) => { listeners[type] = heard },
})
const getComputedStyle = (at) => at.style
const make = (values = {}) => Object.assign(new EventTarget(), {
  nodeType: 1, localName: 'div', style: { overflowX: 'visible', overflowY: 'visible' },
  scrollWidth: 100, clientWidth: 100, scrollHeight: 100, clientHeight: 100, matches: () => false,
}, values)
new Function('window', 'EventTarget', 'getComputedStyle', `(${PAGE_WHEEL})()`)(window, EventTarget, getComputedStyle)

const seat = make({ matches: () => true })
const document = { nodeType: 9 }
let time = 0
const over = (...path) => {
  posted.length = 0
  time += 1000
  listeners.pointerover({ timeStamp: time, composedPath: () => [...path, document, window] })
  return posted.map(({ kind, across, down }) => [kind, across, down])
}
const both = [['wheel', true, true]]
const neither = [['wheel', false, false]]
const reset = () => over(make({ localName: 'iframe' }), seat)

assert.deepEqual(over(make(), seat), neither, 'plain content leaves the wheel to the window')
assert.deepEqual(over(make(), seat), [], 'and says so once')
assert.deepEqual(over(make({ localName: 'iframe' }), seat), both, 'what a frame does cannot be seen')

const long = { scrollHeight: 400, style: { overflowX: 'visible', overflowY: 'auto' } }
assert.deepEqual(over(make(), make(long), seat), [['wheel', false, true]], 'a list scrolls down')
reset()
assert.deepEqual(over(make({ ...long, scrollHeight: 100 }), seat), neither, 'one that fits does not')
assert.deepEqual(over(make({ scrollWidth: 400, style: { overflowX: 'scroll', overflowY: 'hidden' } }), seat), [['wheel', true, false]])
reset()
assert.deepEqual(over(make({ scrollHeight: 400 }), seat), neither, 'cut-off content does not scroll')
assert.deepEqual(over(make({ localName: 'textarea', scrollHeight: 400 }), seat), [['wheel', false, true]])

reset()
assert.deepEqual(over(make(), seat, make(long)), neither, 'what the box stands in is not the plugin\'s')
assert.deepEqual(over(make()), both, 'a menu over the window keeps the wheel')

// A map that zooms, in each of the ways to listen.
over(make(), seat)
const map = make()
map.addEventListener('wheel')
assert.equal(heard.at(-1), 'wheel', 'the listener is still added')
assert.deepEqual(over(make(), map, seat), both)
over(make(), seat)
assert.deepEqual(over(make({ onwheel () {} }), seat), both)
over(make(), seat)
assert.deepEqual(over(make({ __reactProps$a1: { onWheel () {} } }), seat), both)
over(make(), seat)
const root = make({ _reactListeninga1: true, __reactProps$a1: {} })
root.addEventListener('wheel')
assert.deepEqual(over(make(), root, seat), [], 'React listens on every root')
const other = make()
other.addEventListener('click')
assert.deepEqual(over(other, seat), [])

// Content that grew under a resting pointer.
const grows = make({ style: long.style })
over(grows, seat)
grows.scrollHeight = 400
posted.length = 0
const move = (after) => listeners.pointermove({ timeStamp: time + after, composedPath: () => [grows, seat, document, window] })
move(50)
assert.deepEqual(posted, [], 'not at every move')
move(250)
assert.deepEqual(posted, [{ kind: 'wheel', across: false, down: true }])
