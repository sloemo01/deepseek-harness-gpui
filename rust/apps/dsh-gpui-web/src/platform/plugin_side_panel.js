// `ctx.sidebarRight` and `ctx.layout` for the plugins of the page beside the
// window.
//
// The window draws the right sidebar. The page has a hidden one of its own,
// which a plugin's calls would change instead: its button would open nothing.
// The calls that open, close and show tabs go to the window, which reports the
// tabs it has. What a call changes counts at once, as in the original, since a
// plugin may ask for it in the next line; the window's report replaces it.
// The window hears how the tab types are called, and of their Start page cards.
//
// The window also draws the main column and the left sidebar. A plugin's button
// that opens a page or goes back to the chat asks the window for it, and the
// page's own layout service keeps what is shown, for the plugins that read it.
(shown) => {
  const GUIDE = 'guide'
  // Tab types whose packages this page leaves out, and the window has itself.
  const OF_THE_WINDOW = new Set(['files', 'text', 'subagentchat'])
  // The addresses those open; a plugin's own type may claim one before them.
  const WINDOW_ADDRESSES = [['dsh-resource://file/session/', 'text'], ['dsh-resource://subagentchat/session/', 'subagentchat']]
  // Pages of the window whose packages this page leaves out.
  const PAGES_OF_THE_WINDOW = new Set(['plugins', 'schedules', 'forge-review'])
  let state = shown
  let types
  let main
  let kept = false

  const ask = (call) => { window.webkit?.messageHandlers?.dshBridge?.postMessage(JSON.stringify({ kind: 'sidebar', call })) }
  const session = () => {
    if (state.session === undefined) throw new Error('sidebarRight: no session surface is mounted')
    return state.session
  }
  // A plugin's tab is known by its implementation, which has a type.
  const said = (text) => { try { return text() } catch { return undefined } }
  let named
  const name = () => {
    if (types === undefined) return
    const call = {
      do: 'types',
      titles: Object.fromEntries(types.entries().map(type => [type.id, said(() => type.title(`sidebar://${type.kind}`))])),
      cards: types.guide().map(({ providerId, title, description }) => ({ id: providerId, title: said(title), description: said(() => description?.()) })),
    }
    const text = JSON.stringify(call)
    if (text !== named) ask(call)
    // The sizes the original draws them at.
    window.__dshToolViews?.cards(types.guide().filter(({ icon }) => icon !== undefined).map(({ providerId, icon }, index) => ({
      id: providerId, Icon: icon, size: call.cards.find(({ id }) => id === providerId)?.description === undefined ? 22 : 26,
    })))
    named = text
  }
  const kindOf = (tab) => tab.kind ?? types.entries().find(type => type.id === tab.plugin)?.kind ?? tab.plugin
  const record = (tab) => ({ id: tab.id, kind: kindOf(tab), contentId: `sidebar://${kindOf(tab)}`, title: tab.title })
  const open = (id) => state.tabs.some(tab => tab.id === id)
  const typeOf = (kind) => {
    const type = types.get(kind)
    if (type === undefined && !OF_THE_WINDOW.has(kind)) throw new Error(`sidebarRight: no tab type is registered as "${kind}"`)
    return type
  }

  // 0.4.0: a tab opened in the background leaves the shown tab and the sidebar as
  // they are. A new tab with `replaceTab` takes that one's place, in front.
  const placed = (tabs, id, options) => {
    const replaced = state.tabs.some(tab => tab.id === options.replaceTab) ? options.replaceTab : undefined
    if (replaced === undefined && options.openMode?.startsWith('background-') === true) {
      return { ...state, tabs, active: state.active ?? id }
    }
    const kept = replaced === undefined || open(id) ? tabs : tabs.filter(tab => tab.id !== replaced)
    return { ...state, tabs: kept, active: id, expanded: true }
  }

  const calls = {
    openTab (kind, options = {}) {
      session()
      const type = typeOf(kind)
      const known = type?.multiple === true ? undefined : state.tabs.find(tab => kindOf(tab) === kind)
      const id = known?.id ?? `gpui:${type?.id ?? kind}`
      const tabs = known === undefined ? [...state.tabs, { id, kind, title: type?.title?.(`sidebar://${kind}`) ?? kind }] : state.tabs
      state = placed(tabs, id, options)
      ask({ do: 'open', kind, providerId: type?.id, options })
    },
    // The window gives the tab its id; until it reports it, the address is one.
    openResource (address, options = {}) {
      session()
      const type = options.kind === undefined ? types.candidates(address)[0] : typeOf(options.kind)
      if (options.kind !== undefined && type?.canOpen?.(address) === false) {
        throw new Error(`sidebarRight: tab type "${options.kind}" refuses "${address}"`)
      }
      const kind = type?.kind ?? options.kind ?? WINDOW_ADDRESSES.find(([start]) => address.startsWith(start))?.[1]
      if (kind === undefined || !address.startsWith('dsh-resource://')) {
        throw new Error(`sidebarRight: no registered tab type claims "${address}"`)
      }
      const title = said(() => type?.title?.(address)) ?? address.split('/').at(-1)
      const tabs = open(address) ? state.tabs : [...state.tabs, { id: address, kind, title }]
      state = placed(tabs, address, options)
      ask({ do: 'openResource', address, kind, providerId: type?.id, options })
    },
    close (id) {
      session()
      if (!open(id)) return
      const at = state.tabs.findIndex(tab => tab.id === id)
      const tabs = state.tabs.filter(tab => tab.id !== id)
      // The last tab takes the sidebar with it, except for the Start page.
      if (tabs.length === 0 && kindOf(state.tabs[at]) === GUIDE) return
      const active = state.active === id ? tabs[Math.min(at, tabs.length - 1)]?.id : state.active
      state = { ...state, tabs, active, expanded: state.expanded && tabs.length > 0 }
      ask({ do: 'close', id })
    },
    focus (id, { reveal = false } = {}) {
      session()
      if (!open(id)) return
      state = { ...state, active: id, expanded: state.expanded || reveal }
      ask(reveal ? { do: 'focus', id, reveal } : { do: 'focus', id })
    },
    hide (id) { if (open(id) && state.expanded) calls.toggleExpanded() },
    toggleExpanded () {
      session()
      state = { ...state, expanded: !state.expanded }
      ask({ do: 'expand', expanded: state.expanded })
    },
    isExpanded: () => state.session !== undefined && state.expanded,
    active () {
      const tab = state.session === undefined ? undefined : state.tabs.find(row => row.id === state.active)
      return tab === undefined ? undefined : record(tab)
    },
    tabsIn: (id) => id !== undefined && id === state.session ? state.tabs.map(record) : [],
  }

  const adoptLayout = (layout) => {
    const { selectPanel } = layout
    let page = null
    // As the original's sidebar does, a choice of the window ends what a plugin
    // was still opening.
    const showing = (id) => {
      layout.beginNavigation()
      layout.panels.selectPanel(id)
      page = id
    }
    layout.selectPanel = (id) => {
      if (kept) return
      if (PAGES_OF_THE_WINDOW.has(id)) showing(id)
      else { selectPanel.call(layout, id); page = id }
      ask({ do: 'page', id })
    }
    layout.toggleSidebar = () => ask({ do: 'toggleSidebar' })
    main = () => { if ((state.page ?? null) !== page) showing(state.page ?? null) }
    main()
  }

  window.__dshSidePanel = {
    adopt (ctx) {
      ctx.inject(['layout'], (ready) => { adoptLayout(ready.get('layout')) })
      ctx.inject(['sidebarRight', 'sidebarRightTabs'], (ready) => {
        types = ready.get('sidebarRightTabs')
        Object.assign(ready.get('sidebarRight'), calls)
        name()
        return types.subscribe(name)
      })
    },
    // Names may be in another language by now.
    show (next) { state = next; name(); main?.() },
    /** Runs `go`, which navigates for the window: what the main column shows stays. */
    keepPage (go) {
      kept = true
      try { go() } finally { kept = false }
    },
  }
}
