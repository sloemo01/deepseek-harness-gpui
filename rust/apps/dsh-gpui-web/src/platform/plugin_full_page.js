// Runs before the full Web client's own scripts, and fits it into the window.
//
// The window draws its way back to the native interface beside its own buttons,
// at the left of the title strip. The client's controls there move over by the
// button's width and gap.
//
// The person keeps the open Session and its unsent text when the client takes
// the window (`enter`) and when it gives the window back. For the way back the
// client reports both whenever they change: a page that is stuck by then is
// asked nothing.
() => {
  const style = document.createElement('style')
  const room = 34
  // The client's own clearances: 160px beside the window's buttons, 84px in full screen.
  style.textContent = `
    html[data-platform=darwin] [data-shell-leading] { margin-left: ${room}px }
    html[data-platform=darwin] :is([data-sidebar-collapsed], [data-sidebar-drawer]) { --dsh-frame-leading-clearance: ${160 + room}px !important }
    html[data-platform=darwin][data-fullscreen] :is([data-sidebar-collapsed], [data-sidebar-drawer]) { --dsh-frame-leading-clearance: ${84 + room}px !important }
    html[data-platform=darwin][data-fullscreen] [data-window-drag]:has(+ [data-window-drag]) > :first-child { margin-left: ${room}px }
  `
  const add = () => (document.head ?? document.documentElement).append(style)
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
