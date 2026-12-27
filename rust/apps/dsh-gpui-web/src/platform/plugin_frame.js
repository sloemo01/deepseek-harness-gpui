// Runs before every other script of the plugin page in the browser version,
// where the page is an iframe over the window's canvas. It does what the page
// view of the Mac app does: starts the scripts the window gives the page, runs
// what the window asks, reports to it, and leaves the pointer, the wheel and
// the keyboard to the window wherever they are not the page's.
//
// The window keeps its side on the iframe element, as `dshCarrier`:
//   start     script text to run first
//   tell      takes a message of the page
//   reply     takes the answer to `run`
//   full      whether this is the original's whole page
//   input     areas that take the pointer, as [x, y, width, height]; all if undefined
//   wheel     { passed, kept }: areas that leave the wheel to the window, and the
//             areas inside, as [area, across, down], that scroll themselves
// and this script adds `run`, `changed` and `close`.
(() => {
  const frame = window.frameElement
  const carrier = frame?.dshCarrier
  if (carrier === undefined) return
  const outside = window.parent
  const over = new AbortController()
  const listen = (target, type, listener, options) => {
    target.addEventListener(type, listener, { capture: true, signal: over.signal, ...options })
  }

  window.webkit = { messageHandlers: { dshBridge: { postMessage: (message) => carrier.tell(String(message)) } } }

  // A phone can open the browser version over the local network, without
  // encryption. Browsers leave these two out there, and plugins expect them.
  const { crypto, navigator, document: page } = window
  crypto.randomUUID ??= () => {
    const bytes = crypto.getRandomValues(new Uint8Array(16))
    bytes[6] = bytes[6] & 0x0f | 0x40
    bytes[8] = bytes[8] & 0x3f | 0x80
    const digits = Array.from(bytes, (byte) => byte.toString(16).padStart(2, '0')).join('')
    return digits.replace(/^(.{8})(.{4})(.{4})(.{4})/, '$1-$2-$3-$4-')
  }
  if (!navigator.clipboard) {
    const refuse = async () => { throw new DOMException('The clipboard needs an encrypted page', 'NotAllowedError') }
    const writeText = async (text) => {
      const focused = page.activeElement
      const field = page.createElement('textarea')
      field.value = text
      field.readOnly = true
      field.style.cssText = 'position:fixed;top:0;left:-9999px;font-size:16px'
      // Nothing outside an open dialog can be selected.
      ;(focused?.closest('dialog') ?? page.body).append(field)
      field.select()
      const copied = page.execCommand('copy')
      field.remove()
      focused?.focus()
      if (!copied) await refuse()
    }
    const clipboard = { writeText, write: refuse, readText: refuse, read: refuse }
    Object.defineProperty(navigator, 'clipboard', { value: clipboard, configurable: true })
  }

  carrier.run = (id, script) => {
    queueMicrotask(() => {
      let value
      try {
        value = (0, eval)(script)
      } catch {
        value = undefined
      }
      carrier.reply(id, typeof value === 'string' ? value : undefined)
    })
  }

  const holds = ([x, y, width, height], at) => at.x >= x && at.x < x + width && at.y >= y && at.y < y + height
  const inPage = (event) => {
    const { left, top } = frame.getBoundingClientRect()
    return { x: event.clientX - left, y: event.clientY - top }
  }

  const canvas = () => outside.document.querySelector('body > canvas')
  const keyboard = () => outside.document.querySelector('body > textarea')

  // The window's own copy of an event of the page, where it happened.
  const copies = new WeakSet()
  const give = (event, kind, more, { left, top } = frame.getBoundingClientRect()) => {
    const target = canvas()
    if (!target) return
    const { ctrlKey, shiftKey, altKey, metaKey } = event
    const at = { clientX: event.clientX + left, clientY: event.clientY + top }
    const copy = new outside[kind](event.type, { bubbles: true, cancelable: true, ctrlKey, shiftKey, altKey, metaKey, ...at, ...more })
    // Chromium gets these wrong in an event that a script made, on a screen
    // with more than one pixel to the point.
    const ground = target.getBoundingClientRect()
    Object.defineProperties(copy, { offsetX: { value: at.clientX - ground.left }, offsetY: { value: at.clientY - ground.top } })
    // Tells a wheel from a trackpad, and cannot be given to a new event.
    for (const old of ['wheelDeltaX', 'wheelDeltaY']) if (old in event) Object.defineProperty(copy, old, { value: event[old] })
    copies.add(copy)
    target.dispatchEvent(copy)
  }

  // An iframe takes the pointer as a whole or not at all, so that follows the
  // pointer. A press stays with whom it began.
  let last
  let pressed = false
  const takes = (at) => carrier.input === undefined || (at !== undefined && carrier.input.some((area) => holds(area, at)))

  // A finger says nothing before it lands, so there the frame takes the pointer
  // under a pane of strips that leave out the areas. What lands on a strip is
  // the window's. One strip with holes would not do: a browser that starts to
  // scroll does not see them, and the page below stays where it is.
  const fingers = matchMedia('(pointer: coarse)').matches
  const PANE_MS = 100
  let pane
  let paned = -Infinity
  let pending
  const strips = []
  const resting = new Set()
  // What is left of a box around `areas`, which may overlap.
  const around = (width, height, areas) => {
    const lines = [0, height, ...areas.flatMap(([, y, , tall]) => [y, y + tall])].filter((y) => y >= 0 && y <= height)
    const rows = [...new Set(lines)].sort((a, b) => a - b)
    const boxes = []
    rows.slice(1).forEach((bottom, at) => {
      const y = rows[at]
      const add = (x, right) => {
        if (right <= x) return
        const above = boxes.find((box) => box.x === x && box.right === right && box.bottom === y)
        if (above) above.bottom = bottom
        else boxes.push({ x, y, right, bottom })
      }
      const across = areas.filter(([, top, , tall]) => top < bottom && top + tall > y).sort(([a], [b]) => a - b)
      let x = 0
      for (const [left, , wide] of across) {
        add(x, Math.min(left, width))
        x = Math.max(x, left + wide)
      }
      add(x, width)
    })
    return boxes
  }
  const onPane = {
    pointerdown: 'PointerEvent', pointermove: 'PointerEvent', pointerup: 'PointerEvent', pointercancel: 'PointerEvent', wheel: 'WheelEvent',
    touchend: undefined, contextmenu: undefined, gesturestart: undefined, gesturechange: undefined,
  }
  const place = () => {
    pending = undefined
    // A finger's events go to the strip it landed on until it is lifted.
    if (resting.size > 0) return
    paned = performance.now()
    const { left, top, width, height } = frame.style
    const boxes = carrier.input?.length ? around(parseFloat(width), parseFloat(height), carrier.input) : []
    if (pane === undefined && boxes.length > 0) {
      pane = outside.document.createElement('div')
      pane.style.cssText = 'position:fixed;width:0;height:0;user-select:none;-webkit-user-select:none;-webkit-touch-callout:none'
      for (const [type, kind] of Object.entries(onPane)) {
        listen(pane, type, (event) => {
          // No click or mouse events after a touch: they would move the focus.
          if (event.cancelable) event.preventDefault()
          if (kind === undefined) return
          const { button, buttons, pointerId, pointerType, isPrimary, deltaX, deltaY, deltaMode } = event
          if (type === 'pointerdown') resting.add(pointerId)
          give(event, kind, kind === 'WheelEvent' ? { deltaX, deltaY, deltaMode } : { button, buttons, pointerId, pointerType, isPrimary }, { left: 0, top: 0 })
          if (['pointerup', 'pointercancel'].includes(type) && resting.delete(pointerId)) place()
        }, { capture: false, passive: false })
      }
      frame.after(pane)
    }
    if (pane === undefined) return
    Object.assign(pane.style, { left, top })
    while (strips.length < boxes.length) {
      const strip = outside.document.createElement('div')
      strip.style.cssText = 'position:absolute;touch-action:none'
      strips.push(strip)
      pane.append(strip)
    }
    strips.forEach(({ style }, at) => {
      const box = boxes[at]
      if (box === undefined) style.display = 'none'
      else Object.assign(style, { display: 'block', left: `${box.x}px`, top: `${box.y}px`, width: `${box.right - box.x}px`, height: `${box.bottom - box.y}px` })
    })
  }

  carrier.changed = () => {
    const under = fingers && carrier.input?.length > 0
    if (fingers && (under || pane !== undefined)) {
      // The areas move with every frame of a scroll.
      if (!under || performance.now() - paned >= PANE_MS) {
        clearTimeout(pending)
        place()
      } else pending ??= setTimeout(place, PANE_MS)
    }
    if (!pressed) frame.style.pointerEvents = under || takes(last) ? 'auto' : 'none'
  }
  const follow = (at, event) => {
    last = at
    pressed = event.buttons !== 0
    carrier.changed()
  }

  // A press without a move before it, of a finger or a script, begins with
  // whom the pointer was last. That side hands it to the other one. It may end
  // on either: the pointer is the page's as soon as the frame takes it.
  let astray
  let forPage = false
  let ending = false
  // The finger on the page, once it is known where it landed, and the browser's
  // number for it.
  let finger
  let pointer
  // The window may have cut its own menu out of an area of the page.
  const onPage = ({ clientX, clientY }) => {
    frame.style.pointerEvents = 'auto'
    return outside.document.elementFromPoint(clientX, clientY) === frame
  }
  const press = (at) => {
    if (Math.hypot(at.x - astray.x, at.y - astray.y) > 10) return
    const target = document.elementFromPoint(at.x, at.y)
    target?.closest('a, button, input, select, textarea, [contenteditable], [tabindex]')?.focus()
    target?.dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true, view: window, clientX: at.x, clientY: at.y }))
  }
  const keep = (event) => {
    event.preventDefault()
    event.stopImmediatePropagation()
  }
  for (const type of ['pointermove', 'pointerdown', 'pointerup', 'pointercancel']) {
    listen(outside, type, (event) => {
      if (copies.has(event)) return
      const at = inPage(event)
      if (type === 'pointerdown') {
        astray = frame.style.pointerEvents === 'none' && takes(at) && onPage(event) ? at : undefined
        forPage = true
      }
      if (astray !== undefined && forPage) {
        keep(event)
        if (type === 'pointerup') press(at)
      }
      follow(at, event)
      if (!pressed) astray = undefined
    }, { passive: false })
    listen(window, type, (event) => {
      if (copies.has(event)) return
      const at = { x: event.clientX, y: event.clientY }
      if (type === 'pointerdown') {
        astray = takes(at) ? undefined : at
        forPage = false
        pointer = event.pointerId
      }
      if (finger?.given) keep(event)
      if (astray !== undefined) {
        keep(event)
        if (!forPage) {
          const { button, buttons, pointerId, pointerType } = event
          give(event, 'PointerEvent', { button, buttons, pointerId, pointerType })
        }
        if (type === 'pointerup') {
          if (forPage) press(at)
          ending = true
          setTimeout(() => { ending = false })
        }
      }
      follow(at, event)
      if (!pressed) astray = undefined
    }, { passive: false })
  }
  listen(window, 'click', (event) => {
    if (ending) keep(event)
  })

  // Files from outside belong to the window, unless the page is all there is.
  listen(window, 'dragover', (event) => {
    if (!carrier.full && event.dataTransfer?.types.includes('Files')) frame.style.pointerEvents = 'none'
  })

  // A scroll gesture stays with whom it began, also while what is under the
  // pointer moves. A browser does not say where one begins: a pause does.
  const PAUSE = 150
  let turned = -Infinity
  let passing = false
  const goesOn = (event) => {
    const before = turned
    turned = event.timeStamp + event.view.performance.timeOrigin
    return turned - before < PAUSE
  }
  const leaves = (event) => {
    const at = { x: event.clientX, y: event.clientY }
    const { passed, kept } = carrier.wheel ?? { passed: [], kept: [] }
    const down = Math.abs(event.deltaY) >= Math.abs(event.deltaX)
    return passed.some((area) => holds(area, at))
      && !kept.some(([area, scrollsAcross, scrollsDown]) => holds(area, at) && (down ? scrollsDown : scrollsAcross))
  }
  listen(outside, 'wheel', (event) => {
    if (copies.has(event)) return
    goesOn(event)
    passing = true
  }, { passive: true })
  listen(window, 'wheel', (event) => {
    if (!goesOn(event)) passing = leaves(event)
    if (!passing) return
    keep(event)
    const { deltaX, deltaY, deltaMode } = event
    give(event, 'WheelEvent', { deltaX, deltaY, deltaMode })
  }, { passive: false })

  // A finger's scroll is the page's wherever something under it scrolls that
  // way. The window gets the others: a chat goes on under the page's cards, and
  // the sidebars come in from the sides.
  const SLOP = 8
  const HOLD = 450
  const hand = (type, { x, y }) => {
    finger.known = type === 'pointerdown' || type === 'pointermove'
    // No finger of the window's own has this number.
    const more = { button: 0, buttons: finger.known ? 1 : 0, pointerId: 1 << 30, pointerType: 'touch', isPrimary: true }
    give({ type, clientX: x, clientY: y }, 'PointerEvent', more)
  }
  const drop = () => {
    if (finger?.known) hand('pointercancel', finger)
    finger = undefined
  }
  const usedAt = (path, across, by) => path.some((node) => {
    if (node.nodeType !== 1) return false
    if (node.matches('input[type=range]')) return across
    const { overflowX, touchAction } = getComputedStyle(node)
    if (!['auto', 'manipulation'].includes(touchAction) && !touchAction.includes(across ? 'pan-x' : 'pan-y')) return true
    const room = node.scrollWidth - node.clientWidth
    const scrolls = node === document.scrollingElement ? !['hidden', 'clip'].includes(overflowX) : ['auto', 'scroll'].includes(overflowX)
    return across && scrolls && room > 1 && (by > 0 ? node.scrollLeft > 0 : node.scrollLeft < room - 1)
  })
  const forWindow = ({ x, y, path }, dx, dy) => {
    const across = Math.abs(dx) > Math.abs(dy)
    return !usedAt(path, across, dx) && (across || leaves({ clientX: x, clientY: y, deltaX: dx, deltaY: dy }))
  }
  const held = (event) => finger && [...event.changedTouches].find(({ identifier }) => identifier === finger.id)
  // Last of all, since the page may use the finger itself.
  listen(window, 'touchstart', (event) => {
    if (finger?.given) return
    drop()
    if (carrier.full || astray !== undefined || event.touches.length > 1) return
    const [{ identifier, clientX, clientY }] = event.touches
    finger = { id: identifier, x: clientX, y: clientY, since: event.timeStamp, path: event.composedPath() }
    // It stops a chat that is still gliding.
    if (leaves({ clientX, clientY, deltaX: 0, deltaY: 1 })) hand('pointerdown', finger)
  }, { capture: false, passive: true })
  listen(window, 'touchmove', (event) => {
    // The browser would take the finger for a scroll, and the window lose it.
    if (astray !== undefined && event.cancelable) event.preventDefault()
    const touch = held(event)
    if (!touch) return
    const at = { x: touch.clientX, y: touch.clientY }
    if (!finger.given) {
      const [dx, dy] = [at.x - finger.x, at.y - finger.y]
      const far = Math.hypot(dx, dy) > SLOP
      const free = !event.defaultPrevented && event.cancelable && event.timeStamp - finger.since < HOLD
      if (!free || !forWindow(finger, dx, dy)) {
        if (far) drop()
        return
      }
      event.preventDefault()
      if (!far) return
      // What a page is told when the browser takes a finger to scroll.
      const taken = new window.PointerEvent('pointercancel', { bubbles: true, pointerId: pointer, pointerType: 'touch', isPrimary: true })
      copies.add(taken)
      finger.path[0].dispatchEvent(taken)
      if (!finger.known) hand('pointerdown', finger)
      finger.given = true
    } else if (event.cancelable) event.preventDefault()
    hand('pointermove', at)
  }, { capture: false, passive: false })
  for (const [type, as] of [['touchend', 'pointerup'], ['touchcancel', 'pointercancel']]) {
    listen(window, type, (event) => {
      const touch = held(event)
      if (!touch) return
      if (finger.given) {
        if (event.cancelable) event.preventDefault()
        hand(as, { x: touch.clientX, y: touch.clientY })
        finger = undefined
      } else drop()
    }, { capture: false, passive: false })
  }

  // A page that takes no pointer takes no keyboard either: its scripts would
  // move the focus out of the window's message box.
  listen(window, 'focusin', () => {
    if (carrier.input?.length === 0) keyboard()?.focus()
  })
  // The window's shortcuts work from the page too, and what is typed where the
  // page has no use for it is the window's, unless the page has it all.
  const EDITS = new Set(['a', 'c', 'v', 'x', 'y', 'z'])
  const PRESSED = ['button', 'checkbox', 'color', 'file', 'image', 'radio', 'range', 'reset', 'submit'].map((type) => `[type=${type}]`)
  const FIELDS = `textarea, select, [contenteditable]:not([contenteditable=false]), input:not(${PRESSED})`
  const unused = (event) => {
    if (event.key === 'Escape') return true
    const [on] = event.composedPath()
    if (on.matches?.(FIELDS)) return false
    if (event.key.length === 1 && event.key !== ' ') return true
    return on === document.body && [' ', 'Enter', 'Backspace', 'Delete'].includes(event.key)
  }
  listen(window, 'keydown', (event) => {
    if (carrier.full || event.defaultPrevented || event.isComposing) return
    const shortcut = event.metaKey || event.ctrlKey
    if (shortcut ? EDITS.has(event.key.toLowerCase()) : !unused(event)) return
    if (!shortcut && event.key !== 'Escape') keyboard()?.focus()
    const { key, code, location, repeat, ctrlKey, shiftKey, altKey, metaKey } = event
    const copy = new outside.KeyboardEvent('keydown', {
      key, code, location, repeat, ctrlKey, shiftKey, altKey, metaKey, bubbles: true, cancelable: true,
    })
    if (keyboard()?.dispatchEvent(copy) === false) event.preventDefault()
  }, { capture: false })

  // The page never leaves the Host; an address elsewhere gets its own tab.
  listen(window, 'click', (event) => {
    if (event.defaultPrevented) return
    const link = event.composedPath().find((node) => node.localName === 'a' && typeof node.href === 'string')
    if (link === undefined || !/^https?:/.test(link.href) || link.origin === window.location.origin) return
    event.preventDefault()
    window.open(link.href, '_blank', 'noopener')
  }, { capture: false })

  // A browser paints a frame's own ground unless both sides agree on the scheme.
  const scheme = () => { frame.style.colorScheme = getComputedStyle(document.documentElement).colorScheme }
  const watched = new MutationObserver(scheme)
  watched.observe(document.documentElement, { attributes: true })
  watched.observe(document.head, { childList: true, subtree: true })
  listen(matchMedia('(prefers-color-scheme: dark)'), 'change', scheme)
  listen(window, 'load', () => {
    watched.observe(document.body, { attributes: true })
    scheme()
  })
  scheme()

  carrier.close = () => {
    over.abort()
    clearTimeout(pending)
    pane?.remove()
    watched.disconnect()
  }
  listen(window, 'pagehide', carrier.close)
  carrier.changed()
  ;(0, eval)(carrier.start)
})()
