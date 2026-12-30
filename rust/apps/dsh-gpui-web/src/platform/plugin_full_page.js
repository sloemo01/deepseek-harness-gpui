// Runs before the full Web client's own scripts, and fits it into the window.
//
// The window draws its way back to the native interface beside its own buttons,
// at the left of the title strip. The client's controls there move over by the
// button's width and gap.
//
// The page always marks itself as the Mac app's window. The client has its layout
// for phones in browsers only, so in one a narrow page goes without the mark.
//
// The person keeps the open Session and its unsent text when the client takes
// the window (`enter`) and when it gives the window back. For the way back the
// client reports both whenever they change: a page that is stuck by then is
// asked nothing.
//
// On a phone a plugin may have a control of its own where the window draws that
// button. The page then names another place for it.
(desktop) => {
  const style = document.createElement('style')
  const room = 34
  // Marks of a View of a plugin for 0.3, which the client of 0.4 no longer
  // reads inside the View. `data-conversation-composer-overlay` lets the View
  // reach the lower edge of the window, below the composer.
  const scroll = '[data-conversation-scroll]'
  const over = ':has([data-conversation-composer-overlay])'
  const marks = `
    ${scroll}:has([data-conversation-overscroll=none]) { overscroll-behavior-y: none }
    ${scroll}:has([data-conversation-scroll-anchor=none]) { overflow-anchor: none }
    ${scroll}${over} { scrollbar-gutter: auto; position: relative; overflow: hidden auto }
    ${scroll} > [data-slot="conversation.session"] > [class*=_viewArea]${over},
    ${scroll} > [data-slot-factory-children="conversation.content:views"] > [data-slot="conversation.session"] > [class*=_viewArea]${over} { flex: 1 1 0; min-height: 0; overflow: hidden }
    ${scroll}${over} > [class*=_composerSeat] { right: var(--dsh-scrollbar-width); position: absolute; bottom: 0; left: 0 }
    [data-conversation-region]${over} [data-width-handle] { display: none }
  `
  // The client's own clearances: 160px beside the window's buttons, 84px in full
  // screen; 88px and 10px for the tabs of a right panel that fills the window.
  // WebKit puts the caret before the command when a press meets the hint after it.
  style.textContent = `
    html[data-platform=darwin] [data-shell-leading] { margin-left: ${room}px }
    html[data-platform=darwin] :is([data-sidebar-collapsed], [data-sidebar-drawer]) { --dsh-frame-leading-clearance: ${160 + room}px !important }
    html[data-platform=darwin][data-fullscreen] :is([data-sidebar-collapsed], [data-sidebar-drawer]) { --dsh-frame-leading-clearance: ${84 + room}px !important }
    html[data-platform=darwin][data-fullscreen] [data-window-drag]:has(+ [data-window-drag]) > :first-child { margin-left: ${room}px }
    html[data-platform=darwin] [data-sidebar-right-panel=fullscreen] [data-dockkit-host=dock][data-dockkit-column="0"] { --dsh-dockkit-strip-inline-start: ${88 + room}px !important }
    html[data-platform=darwin][data-fullscreen] [data-sidebar-right-panel=fullscreen] [data-dockkit-host=dock][data-dockkit-column="0"] { --dsh-dockkit-strip-inline-start: ${10 + room}px !important }
    html:not([data-platform]) [data-shell-leading] { margin-left: ${room}px }
    html:not([data-platform]) [data-sidebar-drawer] { --dsh-frame-leading-clearance: ${48 + room}px !important }
    html:not([data-platform]) [data-sidebar-drawer] [data-slot=sidebar] [data-window-drag] { padding-left: ${8 + room}px }
    html:not([data-platform]) [data-sidebar-right-panel=fullscreen] [data-dockkit-host=dock][data-dockkit-column="0"] { --dsh-dockkit-strip-inline-start: ${10 + room}px !important }
    html:not([data-platform]) [data-shortcut-modal=settings] > :first-child { padding-left: ${16 + room}px !important }
    [data-composer-input] p:last-child::after { pointer-events: none }
    ${marks}
  `
  // The window's button on a phone, in pixels: `app/full_page.rs` has the same.
  const button = { left: 12, top: 11, size: 26 }
  const controls = 'a[href], button, input, select, textarea, summary, [contenteditable=true], [role=button], [role=tab], [role=switch], [role=menuitem]'
  const words = document.createRange()
  const overlaps = (box, at) => box.left < at.right && box.right > at.left && box.top < at.bottom && box.bottom > at.top
  // Whether the page has a control at `left`, or, for a place the button would
  // move to, also words or a picture within `gap` of it.
  const taken = (left, gap) => {
    const at = { left: left - gap, top: button.top - gap, right: left + button.size + gap, bottom: button.top + button.size + gap }
    const steps = [1, button.size / 2 + gap, button.size + 2 * gap - 1]
    for (const x of steps) {
      for (const y of steps) {
        const found = document.elementFromPoint(at.left + x, at.top + y)
        if (found === null) continue
        if (found.closest(controls) !== null) return true
        if (gap === 0) continue
        if (found.closest('svg, img, canvas, video') !== null) return true
        for (const node of found.childNodes) {
          if (node.nodeType !== 3 || node.data.trim() === '') continue
          words.selectNodeContents(node)
          if ([...words.getClientRects()].some((box) => overlaps(box, at))) return true
        }
      }
    }
    return false
  }
  // Its own place where that is free, or the one it has, or the next free one.
  let place = button.left
  const free = () => {
    if (!taken(button.left, 0)) return button.left
    if (place !== button.left && !taken(place, 0)) return place
    for (let left = button.left + 4; left <= innerWidth - button.left - button.size; left += 4) {
      if (!taken(left, 4)) return left
    }
    return button.left
  }
  const keepFree = (narrow) => {
    let said
    let timer
    const look = () => {
      timer = undefined
      place = narrow.matches ? free() : button.left
      if (place !== said) post({ kind: 'corner', left: place })
      said = place
    }
    const soon = () => { timer ??= setTimeout(look, 400) }
    new MutationObserver(soon).observe(document, { subtree: true, childList: true, attributes: true })
    // A drawer that slid in changes nothing in the document.
    addEventListener('transitionend', soon, true)
    addEventListener('resize', soon)
    soon()
  }

  const add = () => {
    const root = document.documentElement
    ;(document.head ?? root).append(style)
    if (desktop) return
    const narrow = matchMedia('(max-width: 767px)')
    let mark
    const fit = () => {
      const { platform } = root.dataset
      if (narrow.matches && platform !== undefined) {
        mark = platform
        delete root.dataset.platform
      } else if (!narrow.matches && platform === undefined && mark !== undefined) root.dataset.platform = mark
    }
    narrow.addEventListener('change', fit)
    new MutationObserver(fit).observe(root, { attributes: true, attributeFilter: ['data-platform'] })
    fit()
    keepFree(narrow)
  }
  if (document.documentElement) add()
  else document.addEventListener('readystatechange', add, { once: true })

  const post = (message) => {
    window.webkit?.messageHandlers?.dshBridge?.postMessage(JSON.stringify(message))
  }
  const report = (why) => {
    post({ kind: 'slotError', key: 'open chat', message: `the open Session is not carried over: ${why}`, abdicated: false })
  }

  let services
  let entered = false
  let watched
  let stop = () => undefined
  let timer
  let last

  const inputOf = (id) => {
    const binding = services.sessions.binding(id)
    return binding === undefined ? undefined : services.conversation.input.for(binding.ctx)
  }

  const tell = () => {
    timer = undefined
    if (!entered || services === undefined || watched === undefined) return
    try {
      const binding = services.sessions.binding(watched)
      const state = inputOf(watched)?.state.getSnapshot()
      if (binding === undefined || state === undefined) return
      const message = {
        kind: 'openChat',
        session: watched,
        blank: binding.session.getSnapshot().blank === true,
        draft: state.draft,
        files: state.attachmentIds.length,
      }
      const text = JSON.stringify(message)
      if (text !== last) post(message)
      last = text
    } catch (error) {
      report(String(error))
    }
  }
  const soon = () => { timer ??= setTimeout(tell, 200) }

  // Follows the Session the client shows, and that Session's unsent text.
  const watch = () => {
    const id = services?.navigation.mainReference?.sessionId
    if (id === watched) return
    stop()
    stop = () => undefined
    watched = id
    if (id === undefined) return
    const state = inputOf(id)?.state
    if (state !== undefined) stop = state.subscribe(soon)
    soon()
  }

  window.__dshFullPage = {
    adopt (ctx) {
      ctx.inject(['uiWorkspace', 'sessions', 'conversation'], (ready) => {
        const navigation = ready.get('uiWorkspace')
        if (typeof navigation?.openSession !== 'function' || typeof navigation.selection?.subscribe !== 'function') {
          return report('its navigation service has no openSession or selection')
        }
        services = { navigation, sessions: ready.get('sessions'), conversation: ready.get('conversation') }
        // The client publishes the selection before it holds the Session.
        const off = navigation.selection.subscribe(() => queueMicrotask(() => {
          try { watch() } catch (error) { report(String(error)) }
        }))
        return () => { off(); stop(); services = undefined; watched = undefined }
      })
    },
    // Without `session` the window shows a new chat of `workspace`, and without
    // either it leaves the choice to the client. `draft` is
    // left out where the window keeps text the client cannot show. The client
    // reports nothing until it has the text, or the window would take over an
    // older one from it.
    async enter ({ session, workspace, draft }) {
      if (services === undefined) return report('its services are not there')
      const { navigation, sessions } = services
      try {
        if (session !== undefined && navigation.mainReference?.sessionId !== session) {
          try {
            navigation.openSession(session)
          } catch {
            // A Session created a moment ago is not in the client's list yet.
            await sessions.refresh()
            navigation.openSession(session)
          }
        }
        const shown = () => navigation.mainReference?.sessionId
        const isNew = () => shown() !== undefined && sessions.binding(shown())?.session.getSnapshot().blank === true
        if (session === undefined && !isNew() && workspace !== undefined) await navigation.openWorkspace(workspace)
        const id = shown()
        const input = id === undefined ? undefined : inputOf(id)
        const free = session === undefined && workspace === undefined
        if (!free && (session === undefined ? !isNew() : id !== session)) return report('it shows another one')
        if (draft !== undefined && input !== undefined && input.state.getSnapshot().draft !== draft) input.setDraft(draft)
        entered = true
        last = undefined
        watch()
        soon()
        input?.focus()
      } catch (error) {
        report(String(error))
      }
    },
  }
}
