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
  const give = (event, kind, more) => {
    const target = canvas()
    if (!target) return
    const { left, top } = frame.getBoundingClientRect()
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
  carrier.changed = () => {
    if (!pressed) frame.style.pointerEvents = takes(last) ? 'auto' : 'none'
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
      const at = { x: event.clientX, y: event.clientY }
      if (type === 'pointerdown') {
        astray = takes(at) ? undefined : at
        forPage = false
      }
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
    watched.disconnect()
  }
  listen(window, 'pagehide', carrier.close)
  carrier.changed()
  ;(0, eval)(carrier.start)
})()
