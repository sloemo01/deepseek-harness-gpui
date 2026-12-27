// The pages of the Browser tab in the original's page, which owns the window.
//
// The original's desktop app shows them in Electron's `<webview>` tags. Without
// those the tab falls back to a frame, and many sites let no page frame them.
// Here a tag stands for a web view of the window: this script says where it is
// and what lies over it, and gives the tag the methods and events the Browser
// tab uses.
//
// Only that package sees `window.dshDesktop`, while it starts: others take it as
// the sign of the whole desktop shell and ask for parts this window lacks.
() => {
  const send = (message) => { window.webkit?.messageHandlers?.dshBridge?.postMessage(JSON.stringify(message)) }
  const workspaces = new Map()
  const openers = new Map()
  const guests = new Map()

  const browser = Object.freeze({
    acquire (workspace) {
      const lease = crypto.randomUUID()
      workspaces.set(lease, String(workspace))
      openers.set(lease, new Set())
      return Promise.resolve({ lease, partition: `dsh-browser:${lease}` })
    },
    release (lease) {
      workspaces.delete(lease)
      openers.delete(lease)
      return Promise.resolve()
    },
    onOpenRequested (lease, listener) {
      openers.get(lease)?.add(listener)
      return () => { openers.get(lease)?.delete(listener) }
    },
  })
  const desktop = Object.freeze({ protocolVersion: 1, browser })
  const takeBack = () => { if (window.dshDesktop === desktop) delete window.dshDesktop }
  window.__dshGuests = Object.freeze({
    lend () {
      if ('dshDesktop' in window) return
      window.dshDesktop = desktop
      // Also when the package fails to start.
      queueMicrotask(takeBack)
    },
    takeBack,
    // The page's own shortcuts work while a site has the keyboard, and the site
    // does not get those keys.
    adopt (ctx) {
      ctx.inject(['shortcuts'], (ready) => {
        const { catalog } = ready.get('shortcuts')
        let last
        const tell = () => {
          const keys = catalog.getSnapshot().filter(row => row.binding !== null && row.binding.secondCode === undefined && row.aria !== undefined)
            .map(({ binding }) => [...binding.modifiers, binding.code].sort().join('+'))
          const text = JSON.stringify(keys)
          if (text !== last) send({ kind: 'guestKeys', keys })
          last = text
        }
        const off = catalog.subscribe(tell)
        tell()
        return off
      })
    },
  })

  // What a thing over the page paints: what holds it may be as large as the
  // window and paint nothing.
  const paints = (style) => !/^(?:rgba\(.*, 0\)|transparent|)$/.test(style.backgroundColor)
    || style.backgroundImage !== 'none' || (style.backdropFilter ?? 'none') !== 'none'
  const meet = (a, b) => {
    const left = Math.max(a.left, b.left); const top = Math.max(a.top, b.top)
    const right = Math.min(a.right, b.right); const bottom = Math.min(a.bottom, b.bottom)
    return right - left >= 1 && bottom - top >= 1 ? { left, top, right, bottom } : undefined
  }
  const flat = (box, ...more) => [box.left, box.top, box.right - box.left, box.bottom - box.top, ...more].map(value => Math.round(value * 2) / 2)

  // The part of the tag that its containers let through.
  const seat = (element) => {
    if (!element.isConnected || !element.checkVisibility({ visibilityProperty: true, opacityProperty: true })) return undefined
    let box = meet(element.getBoundingClientRect(), { left: 0, top: 0, right: innerWidth, bottom: innerHeight })
    for (let up = element.parentElement; box !== undefined && up !== null && up !== document.body; up = up.parentElement) {
      if (getComputedStyle(up).overflow !== 'visible') box = meet(box, up.getBoundingClientRect())
    }
    return box
  }

  const LOOKS = 9
  const covers = (element, box) => {
    const found = new Map()
    const note = (top) => {
      if (top === null || top === element || element.contains(top) || top.contains(element)) return
      let over; let radius = 0
      for (let up = top; up !== null && !up.contains(element); up = up.parentElement) {
        const style = getComputedStyle(up)
        if (paints(style)) { over = up; radius = parseFloat(style.borderTopLeftRadius) || 0 }
      }
      over ??= top
      if (found.has(over)) return
      const part = meet(over.getBoundingClientRect(), box)
      if (part !== undefined) found.set(over, flat(part, radius))
    }
    const width = box.right - box.left; const height = box.bottom - box.top
    for (let across = 0; across < LOOKS; across++) {
      for (let down = 0; down < LOOKS; down++) {
        note(document.elementFromPoint(box.left + width * (across + 0.5) / LOOKS, box.top + height * (down + 0.5) / LOOKS))
      }
    }
    // A hint or a small menu can lie between those points.
    for (const small of document.querySelectorAll('[role=tooltip], [role=menu], [role=listbox], [role=dialog], [role=status], [role=alert]')) {
      const part = small.contains(element) || !small.checkVisibility({ visibilityProperty: true, opacityProperty: true }) ? undefined : meet(small.getBoundingClientRect(), box)
      if (part === undefined) continue
      const top = document.elementFromPoint((part.left + part.right) / 2, (part.top + part.bottom) / 2)
      note(small.contains(top) || getComputedStyle(small).pointerEvents === 'none' ? small : top)
    }
    return [...found.values()]
  }

  const place = (guest) => {
    const box = seat(guest.element)
    const placed = { at: null, covers: [], passive: false }
    if (box !== undefined) {
      placed.at = flat(box)
      placed.passive = getComputedStyle(guest.element).pointerEvents === 'none'
      if (!placed.passive) placed.covers = covers(guest.element, box)
    }
    const text = JSON.stringify(placed)
    if (text === guest.placed) return
    guest.placed = text
    send({ kind: 'guestPlace', lease: guest.lease, ...placed })
  }

  // Anything may move a tag: the page is measured in the frames after a change,
  // for as long as a movement of the page takes.
  const SETTLES = 400
  let until = 0
  let asked = false
  const measure = () => {
    asked = false
    for (const guest of guests.values()) place(guest)
    if (performance.now() < until) ask()
  }
  const ask = () => {
    if (asked || guests.size === 0) return
    asked = true
    requestAnimationFrame(measure)
  }
  const changed = () => { until = performance.now() + SETTLES; ask() }
  let watching
  const watch = () => {
    if (watching !== undefined) return
    watching = { nodes: new MutationObserver(changed), sizes: new ResizeObserver(changed) }
    watching.nodes.observe(document.body, { subtree: true, childList: true, attributes: true, attributeFilter: ['class', 'style', 'hidden', 'open', 'data-state'] })
    for (const name of ['resize', 'transitionrun', 'transitionend', 'animationstart', 'animationend']) window.addEventListener(name, changed, true)
  }
  const rest = () => {
    if (watching === undefined || guests.size > 0) return
    watching.nodes.disconnect()
    watching.sizes.disconnect()
    for (const name of ['resize', 'transitionrun', 'transitionend', 'animationstart', 'animationend']) window.removeEventListener(name, changed, true)
    watching = undefined
  }

  const fire = (guest, name, facts = {}) => { guest.element.dispatchEvent(Object.assign(new Event(name), facts)) }
  const stopped = () => Object.assign(new Error('ERR_ABORTED (-3)'), { code: 'ERR_ABORTED', errno: -3 })
  const settle = (guest, error) => {
    const { waiting } = guest
    guest.waiting = undefined
    if (error === undefined) waiting?.done()
    else waiting?.failed(error)
  }

  const joined = (guest) => {
    guest.lease = guest.element.getAttribute('name') ?? crypto.randomUUID()
    guest.facts = { url: '', title: '', back: false, forward: false, loading: false }
    guest.placed = ''
    guests.set(guest.lease, guest)
    send({ kind: 'guestOpen', lease: guest.lease, workspace: workspaces.get(guest.lease) ?? '' })
    watch()
    watching.sizes.observe(guest.element)
    changed()
    setTimeout(() => { if (guests.get(guest.lease) === guest) fire(guest, 'dom-ready') })
  }
  const left = (guest) => {
    if (guests.get(guest.lease) !== guest) return
    guests.delete(guest.lease)
    watching?.sizes.unobserve(guest.element)
    settle(guest, stopped())
    send({ kind: 'guestGone', lease: guest.lease })
    rest()
  }

  // Tells the tag of its coming and going, which a tag without a name of its
  // own is not told.
  class Mark extends HTMLElement {
    connectedCallback () { joined(this.guest) }
    disconnectedCallback () { left(this.guest) }
  }
  customElements.define('dsh-guest-mark', Mark)

  const dress = (element) => {
    const guest = { element }
    const act = what => () => { send({ kind: 'guestDo', lease: guest.lease, what }) }
    const methods = {
      loadURL: url => new Promise((done, failed) => {
        settle(guest, stopped())
        guest.waiting = { done, failed }
        guest.begun = false
        guest.facts = { ...guest.facts, loading: true }
        send({ kind: 'guestGo', lease: guest.lease, url: String(url) })
      }),
      getURL: () => guest.facts.url,
      getTitle: () => guest.facts.title,
      canGoBack: () => guest.facts.back,
      canGoForward: () => guest.facts.forward,
      isLoading: () => guest.facts.loading,
      // The view begins without a page, so there is nothing to forget.
      clearHistory: () => undefined,
      goBack: act('back'),
      goForward: act('forward'),
      reload: act('reload'),
    }
    for (const [name, value] of Object.entries(methods)) Object.defineProperty(element, name, { value, configurable: true })
    const mark = document.createElement('dsh-guest-mark')
    mark.guest = guest
    mark.hidden = true
    element.append(mark)
    return element
  }
  const make = Document.prototype.createElement
  document.createElement = function (name, ...rest) {
    const element = make.call(this, name, ...rest)
    return String(name).toLowerCase() === 'webview' ? dress(element) : element
  }

  // One of the page's shortcuts, pressed in the site of `lease`.
  window.__dshGuestKey = (lease, code, held) => {
    const guest = guests.get(lease)
    if (guest === undefined) return
    const focused = document.activeElement
    guest.element.dispatchEvent(new KeyboardEvent('keydown', {
      code, bubbles: true, cancelable: true, composed: true, metaKey: held.includes('meta'), altKey: held.includes('alt'), ctrlKey: held.includes('control'), shiftKey: held.includes('shift'),
    }))
    // What the shortcut opened may take the keyboard, a moment later too.
    const follow = () => { if (document.activeElement !== focused && document.activeElement !== document.body) send({ kind: 'guestLeave' }) }
    requestAnimationFrame(() => requestAnimationFrame(follow))
  }

  window.__dshGuest = (lease, news) => {
    const guest = guests.get(lease)
    if (guest === undefined) return
    if (news.popup !== undefined) {
      for (const listener of openers.get(lease) ?? []) listener(news.popup)
      return
    }
    if (news.gone === true) {
      settle(guest, stopped())
      fire(guest, 'render-process-gone')
      return
    }
    const was = guest.facts
    if (news.moved === true) {
      guest.facts = { ...was, url: news.url || was.url, title: news.title, back: news.back, forward: news.forward }
      if (news.title !== was.title) fire(guest, 'page-title-updated', { title: news.title })
      if (guest.facts.url !== was.url || news.back !== was.back || news.forward !== was.forward) fire(guest, 'did-navigate-in-page', { isMainFrame: true, url: guest.facts.url })
      return
    }
    // The view names a page's address from the start, the tag once it is there.
    const starts = news.loading && guest.begun !== true
    guest.facts = { url: (starts ? '' : news.url) || was.url, title: starts ? was.title : news.title, back: news.back, forward: news.forward, loading: news.loading }
    if (starts) {
      guest.begun = true
      guest.arrived = false
      fire(guest, 'did-start-loading')
      fire(guest, 'did-start-navigation', { isMainFrame: true, url: news.url })
      return
    }
    if (news.error !== undefined) {
      guest.begun = false
      fire(guest, 'did-fail-load', { isMainFrame: true, errorCode: news.error.code, errorDescription: news.error.description, validatedURL: news.url })
      settle(guest, Object.assign(new Error(news.error.description), { code: news.error.code }))
      return
    }
    if (news.url !== '' && (news.url !== was.url || guest.arrived !== true)) {
      guest.arrived = true
      fire(guest, 'did-navigate', { url: news.url })
    }
    if (news.title !== was.title) fire(guest, 'page-title-updated', { title: news.title })
    if (!news.loading) {
      guest.begun = false
      fire(guest, 'did-stop-loading')
      settle(guest)
    }
  }
}
