// Runs plugin_frame.js, given as FRAME_START, with stand-ins for a browser's
// two windows: the one DSH draws, and the plugin page's in an iframe over it.
const assert = require('node:assert')

class Place extends EventTarget {
  constructor (origin) {
    super()
    this.performance = { timeOrigin: origin }
  }
}

function browser ({ full = false, left = 0, top = 0 } = {}) {
  const sent = []
  const shortcuts = []
  const focused = []
  const canvas = new EventTarget()
  canvas.getBoundingClientRect = () => ({ left: 0, top: 0 })
  for (const type of ['wheel', 'pointerdown', 'pointermove', 'pointerup']) canvas.addEventListener(type, (event) => sent.push(event))
  const textarea = new EventTarget()
  textarea.focus = () => focused.push('window')
  textarea.addEventListener('keydown', (event) => {
    shortcuts.push(event.key)
    event.preventDefault()
  })
  // Events take their fields from what a script gives them, with half the offset.
  const kind = () => class extends Event {
    constructor (type, { bubbles, cancelable, ...init }) {
      super(type, { bubbles, cancelable })
      Object.assign(this, init)
    }
    get offsetX () { return this.clientX / 2 }
    get offsetY () { return this.clientY / 2 }
  }
  const under = { page: true, inside: null }
  const parent = Object.assign(new Place(0), {
    document: {
      querySelector: (selector) => ({ 'body > canvas': canvas, 'body > textarea': textarea })[selector],
      elementFromPoint: () => under.page && style.pointerEvents === 'auto' ? page.frameElement : canvas,
    },
    WheelEvent: kind(),
    PointerEvent: kind(),
    KeyboardEvent: class extends Event { constructor (type, init) { super(type, init); Object.assign(this, { key: init.key, metaKey: init.metaKey }) } },
  })
  const said = []
  const replies = []
  const carrier = {
    start: 'globalThis.started = (globalThis.started ?? 0) + 1',
    tell: (message) => said.push(message),
    reply: (id, text) => replies.push([id, text]),
    full,
    input: [],
  }
  const style = {}
  const page = Object.assign(new Place(0), {
    frameElement: { dshCarrier: carrier, style, getBoundingClientRect: () => ({ left, top }) },
    parent,
    location: { origin: 'http://127.0.0.1:1' },
    opened: [],
  })
  page.open = (...what) => page.opened.push(what)
  const root = {}
  const body = {}
  const observed = new Set()
  const start = new Function('window', 'document', 'matchMedia', 'getComputedStyle', 'MutationObserver', 'MouseEvent', FRAME_START)
  start(
    page, { documentElement: root, head: {}, body, elementFromPoint: () => under.inside }, () => new EventTarget(), () => ({ colorScheme: root.scheme ?? 'normal' }),
    class { constructor (changed) { this.changed = changed } observe () { observed.add(this) } disconnect () { observed.delete(this) } },
    kind(),
  )
  const event = (type, fields) => Object.defineProperties(
    new Event(type, { cancelable: true, bubbles: true }),
    Object.fromEntries(Object.entries(fields).map(([name, value]) => [name, { value }])),
  )
  const point = (target, type, x, y, buttons = 0) => {
    target.dispatchEvent(event(type, { clientX: x, clientY: y, buttons }))
    return style.pointerEvents
  }
  const wheel = (target, x, y, deltaX, deltaY, timeStamp) => {
    const turn = event('wheel', { clientX: x, clientY: y, deltaX, deltaY, deltaMode: 0, timeStamp, view: target, wheelDeltaX: -3 * deltaX, wheelDeltaY: -3 * deltaY })
    target.dispatchEvent(turn)
    return turn
  }
  return { carrier, style, page, parent, under, sent, shortcuts, focused, said, replies, root, body, observed, event, point, wheel }
}

const later = () => new Promise((resolve) => setTimeout(resolve, 0))

async function main () {
  // Start scripts, messages and answers.
  {
    const { page, carrier, said, replies } = browser()
    assert.equal(globalThis.started, 1, 'the start scripts run once')
    page.webkit.messageHandlers.dshBridge.postMessage('{"kind":"clientReady"}')
    assert.deepEqual(said, ['{"kind":"clientReady"}'])
    carrier.run(7, '"a" + "b"')
    carrier.run(8, '41 + 1')
    carrier.run(9, 'missing.thing')
    assert.deepEqual(replies, [], 'an answer comes later, as from a WKWebView')
    await later()
    assert.deepEqual(replies, [[7, 'ab'], [8, undefined], [9, undefined]], 'only text is an answer')
  }

  // The pointer goes to the page inside its areas alone, wherever the page is.
  {
    const { page, parent, carrier, style, point } = browser({ left: 100, top: 50 })
    assert.equal(style.pointerEvents, 'none')
    carrier.input = [[10, 10, 30, 20]]
    carrier.changed()
    assert.equal(style.pointerEvents, 'none', 'nobody knows where the pointer is')
    assert.equal(point(parent, 'pointermove', 15, 15), 'none')
    assert.equal(point(parent, 'pointermove', 115, 65), 'auto')
    assert.equal(point(page, 'pointermove', 15, 15), 'auto')
    assert.equal(point(page, 'pointermove', 40, 15), 'none', 'its right edge is outside')
    point(page, 'pointermove', 15, 15)
    assert.equal(point(page, 'pointerdown', 15, 15, 1), 'auto')
    assert.equal(point(page, 'pointermove', 300, 300, 1), 'auto', 'a drag stays with the page')
    assert.equal(point(page, 'pointerup', 300, 300), 'none')
    point(parent, 'pointerdown', 300, 300, 1)
    assert.equal(point(parent, 'pointermove', 115, 65, 1), 'none', 'and one that began in the window there')
    assert.equal(point(parent, 'pointerup', 115, 65), 'auto')
    carrier.input = []
    carrier.changed()
    assert.equal(style.pointerEvents, 'none', 'areas may go from under a resting pointer')
    carrier.input = undefined
    carrier.changed()
    assert.equal(style.pointerEvents, 'auto', 'no areas means everywhere')
  }

  // A press that no move announced goes to the side it is on.
  {
    const { page, parent, under, carrier, style, sent, event, point } = browser({ left: 100, top: 50 })
    const clicks = []
    const button = new EventTarget()
    button.closest = () => button
    button.focus = () => clicks.push('focus')
    button.addEventListener('click', ({ clientX, clientY }) => clicks.push([clientX, clientY]))
    under.inside = button
    carrier.input = [[10, 10, 30, 20]]
    carrier.changed()
    const tap = (target, x, y) => {
      point(target, 'pointerdown', x, y, 1)
      return point(target, 'pointerup', x, y)
    }
    under.page = false
    tap(parent, 115, 65)
    assert.deepEqual(clicks, [], 'the window cut something out there')
    point(parent, 'pointermove', 5, 5)
    under.page = true
    assert.equal(tap(parent, 115, 65), 'auto')
    assert.deepEqual(clicks, ['focus', [15, 15]])
    clicks.length = 0
    point(parent, 'pointermove', 5, 5)
    point(parent, 'pointerdown', 115, 65, 1)
    assert.equal(point(page, 'pointerup', 15, 15), 'auto', 'a mouse is let go of in the page')
    assert.deepEqual(clicks, ['focus', [15, 15]])
    await later()
    tap(page, 15, 15)
    assert.equal(sent.length, 0, 'the page has its own press')

    assert.equal(tap(page, 200, 100), 'none')
    assert.deepEqual(sent.map(({ type, clientX, clientY, offsetX, buttons }) => [type, clientX, clientY, offsetX, buttons]), [
      ['pointerdown', 300, 150, 300, 1], ['pointerup', 300, 150, 300, 0],
    ])
    const click = event('click', { composedPath: () => [] })
    page.dispatchEvent(click)
    assert.equal(click.defaultPrevented, true, 'the page does not click as well')
    await later()
    const next = event('click', { composedPath: () => [] })
    page.dispatchEvent(next)
    assert.equal(next.defaultPrevented, false)
  }

  // Files dragged in from outside go to the window.
  {
    const { page, carrier, style, event } = browser()
    carrier.input = undefined
    carrier.changed()
    page.dispatchEvent(event('dragover', { dataTransfer: { types: ['text/plain'] } }))
    assert.equal(style.pointerEvents, 'auto')
    page.dispatchEvent(event('dragover', { dataTransfer: { types: ['Files'] } }))
    assert.equal(style.pointerEvents, 'none')
    const whole = browser({ full: true })
    whole.carrier.input = undefined
    whole.carrier.changed()
    whole.page.dispatchEvent(whole.event('dragover', { dataTransfer: { types: ['Files'] } }))
    assert.equal(whole.style.pointerEvents, 'auto', 'the original takes them itself')
  }

  // The wheel over a code block scrolls the chat, except where the block scrolls.
  {
    const { page, carrier, sent, wheel } = browser({ left: 5, top: 7 })
    const passed = (...turn) => {
      const before = sent.length
      const event = wheel(page, ...turn)
      assert.equal(event.defaultPrevented, sent.length > before, 'what the window gets the page does not')
      return sent.length > before
    }
    assert.equal(passed(10, 10, 0, 30, 0), false, 'no area is passed yet')
    carrier.wheel = { passed: [[0, 0, 100, 100]], kept: [[[20, 20, 40, 40], true, false]] }
    assert.equal(passed(10, 10, 0, 30, 1000), true)
    const { clientX, clientY, offsetX, offsetY, deltaY, wheelDeltaY } = sent.at(-1)
    assert.deepEqual([clientX, clientY, offsetX, offsetY, deltaY, wheelDeltaY], [15, 17, 15, 17, 30, -90])
    assert.equal(passed(30, 30, 30, 0, 1100), true, 'a gesture stays with whom it began')
    assert.equal(passed(30, 30, 30, 0, 2000), false, 'across the block scrolls itself')
    assert.equal(passed(10, 10, 0, 30, 2100), false, 'and keeps that gesture')
    assert.equal(passed(30, 30, 1, 30, 3000), true, 'down it does not')
    assert.equal(passed(200, 10, 0, 30, 4000), false, 'elsewhere the page has the wheel')
  }

  // Keyboard.
  {
    const { page, body, carrier, focused, shortcuts, event } = browser()
    page.dispatchEvent(event('focusin', {}))
    assert.deepEqual(focused, ['window'], 'a page without areas does not keep the keyboard')
    carrier.input = [[0, 0, 5, 5]]
    page.dispatchEvent(event('focusin', {}))
    assert.equal(focused.length, 1)
    const field = { matches: () => true }
    const button = { matches: () => false }
    const press = (target, { on = field, handled = false, ...fields }) => {
      const key = event('keydown', { isComposing: false, metaKey: false, ctrlKey: false, composedPath: () => [on], ...fields })
      if (handled) key.preventDefault()
      target.dispatchEvent(key)
      return key.defaultPrevented
    }
    assert.equal(press(page, { key: 'n', metaKey: true }), true)
    assert.equal(press(page, { key: 'c', metaKey: true }), false)
    assert.equal(press(page, { key: 'n' }), false)
    assert.deepEqual(shortcuts, ['n'])
    assert.equal(focused.length, 1, 'a shortcut leaves the keyboard where it is')
    assert.equal(press(page, { key: 'Escape' }), true, 'a field has no use for Escape')
    assert.equal(focused.length, 1)
    assert.equal(press(page, { key: 'a', on: button }), true, 'nor a button for a letter')
    assert.equal(focused.length, 2, 'and what follows is typed in the window')
    assert.equal(press(page, { key: 'ß', isComposing: true, on: button }), false)
    press(page, { key: 'j', on: button, handled: true })
    for (const key of [' ', 'Enter']) {
      assert.equal(press(page, { key, on: button }), false, 'these press the button')
      assert.equal(press(page, { key, on: body }), true)
    }
    for (const key of ['Tab', 'ArrowDown', 'Shift']) assert.equal(press(page, { key, on: body }), false)
    assert.deepEqual(shortcuts, ['n', 'Escape', 'a', ' ', 'Enter'])
    const whole = browser({ full: true })
    assert.equal(press(whole.page, { key: 'n', metaKey: true }), false)
    assert.equal(press(whole.page, { key: 'a', on: button }), false)
    assert.deepEqual(whole.shortcuts, [], 'the original answers its own')
  }

  // Links that leave the Host.
  {
    const { page, event } = browser()
    const click = (href) => {
      const link = { localName: 'a', href, origin: new URL(href).origin }
      const press = event('click', { composedPath: () => [{ localName: 'span' }, link, page] })
      page.dispatchEvent(press)
      return press.defaultPrevented
    }
    assert.equal(click('http://127.0.0.1:1/x'), false)
    assert.equal(click('mailto:a@b.c'), false)
    assert.equal(click('https://example.com/x'), true)
    assert.deepEqual(page.opened, [['https://example.com/x', '_blank', 'noopener']])
  }

  // Both sides agree on the color scheme, and a closed page watches nothing.
  {
    const { page, parent, carrier, style, root, observed, point } = browser()
    assert.equal(style.colorScheme, 'normal')
    root.scheme = 'dark'
    for (const { changed } of observed) changed()
    assert.equal(style.colorScheme, 'dark')
    carrier.input = [[0, 0, 50, 50]]
    carrier.close()
    assert.equal(point(parent, 'pointermove', 5, 5), 'none')
    assert.equal(point(page, 'pointermove', 5, 5), 'none')
    assert.equal(observed.size, 0)
  }

  // Opened by itself, the page is left alone.
  new Function('window', FRAME_START)({ frameElement: null })
}
main().catch((error) => { console.error(error); process.exit(1) })
