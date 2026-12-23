// `ctx.sidebarRight` for the plugins of the page beside the window.
//
// The window draws the right sidebar. The page has a hidden one of its own,
// which a plugin's calls would change instead: its button would open nothing.
// The calls that open, close and show tabs go to the window, which reports the
// tabs it has. What a call changes counts at once, as in the original, since a
// plugin may ask for it in the next line; the window's report replaces it.
(shown) => {
  const GUIDE = 'guide'
  // Tab types whose packages this page leaves out, and the window has itself.
  const OF_THE_WINDOW = new Set(['files', 'text', 'subagentchat'])
  // The addresses those open; a plugin's own type may claim one before them.
  const WINDOW_ADDRESSES = [['dsh-resource://file/session/', 'text'], ['dsh-resource://subagentchat/session/', 'subagentchat']]
  let state = shown
  let types

  const ask = (call) => { window.webkit?.messageHandlers?.dshBridge?.postMessage(JSON.stringify({ kind: 'sidebar', call })) }
  const session = () => {
    if (state.session === undefined) throw new Error('sidebarRight: no session surface is mounted')
    return state.session
  }
  // A plugin's tab is known by its implementation, which has a type.
  const kindOf = (tab) => tab.kind ?? types.entries().find(type => type.id === tab.plugin)?.kind ?? tab.plugin
  const record = (tab) => ({ id: tab.id, kind: kindOf(tab), contentId: `sidebar://${kindOf(tab)}`, title: tab.title })
  const open = (id) => state.tabs.some(tab => tab.id === id)
  const typeOf = (kind) => {
    const type = types.get(kind)
    if (type === undefined && !OF_THE_WINDOW.has(kind)) throw new Error(`sidebarRight: no tab type is registered as "${kind}"`)
    return type
  }

  const calls = {
    openTab (kind, options = {}) {
      session()
      const type = typeOf(kind)
      const known = type?.multiple === true ? undefined : state.tabs.find(tab => kindOf(tab) === kind)
      const id = known?.id ?? `gpui:${type?.id ?? kind}`
      const tabs = known === undefined ? [...state.tabs, { id, kind, title: type?.title?.(`sidebar://${kind}`) ?? kind }] : state.tabs
      state = { ...state, tabs, active: id, expanded: true }
      ask({ do: 'open', kind, providerId: type?.id, options })
    },
    // The window's own tabs for an address get their ids there.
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
      state = { ...state, expanded: true }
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
    focus (id) {
      session()
      if (!open(id)) return
      state = { ...state, active: id }
      ask({ do: 'focus', id })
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

  window.__dshSidePanel = {
    adopt (ctx) {
      ctx.inject(['sidebarRight', 'sidebarRightTabs'], (ready) => {
        types = ready.get('sidebarRightTabs')
        Object.assign(ready.get('sidebarRight'), calls)
      })
    },
    show (next) { state = next },
  }
}
