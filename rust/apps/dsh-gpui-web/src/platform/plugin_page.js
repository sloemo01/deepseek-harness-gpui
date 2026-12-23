// Runs in the plugin page before its own scripts, and adapts some client
// packages as they load.
//
// Navigation: the window owns which Session is open. The page's own navigation
// would reopen the one it showed last, put its right sidebar on that one, and
// keep up to ten recent Sessions loaded. It gets the window's Session instead.
//
// Styles: the page links a module system older than the packages it loads. The
// renderer reads each module's `isolation`, which that system does not record,
// and installs no stylesheet without it.
//
// Start: a package that reads a service too early fails. In the original
// `dsh-client-hmr` gets the list of packages again after the start, and what
// failed gets a second try. The Host sends no such list, so the page tries.
//
// Plugins page: the window has its own, so the page leaves the original's out.
// What that package gives other ones, `pluginNavigation`, opens the window's.
//
// Chats: what draws for the open Session looks it up in the page's list, reads
// the list once more if it is not there, and gives up. That second read also
// ends, with nothing, before the page is connected; it waits for the list now.
// And it joins a read already under way, whose answer can be older than the
// Session; a Session still missing after that gets a read of its own.
//
// The full Web client is the window's navigation: its styles are adapted, and
// `plugin_full_page.js` reads which Session it shows.
//
// File drag: `file_drag.js` of the web view gives the page that can own the
// window the desktop shell's bridge for this one package.
//
// Parts: `plugin_page_parts.js` completes the page's own ui-primitives.
//
// Settings: in the original `dsh-client-hmr` gives the page parts settings that
// change while the page is open. This page leaves that package out, as its list
// would start what the window holds back; the script takes the settings alone.
// The page's own scripts start a plugin's part without its settings, so the
// script hands them over from the part's context.
(shown, full = false) => {
  let navigation
  let sessions

  const tell = (message) => { window.webkit?.messageHandlers?.dshBridge?.postMessage(JSON.stringify(message)) }

  // Reaches the app's log; a page that stops following keeps old chats loaded.
  const report = (why) => {
    tell({ kind: 'slotError', key: 'navigation', message: `the open Session is not followed: ${why}`, abdicated: false })
  }

  const follow = (again) => {
    if (navigation === undefined) return
    const id = shown
    const main = navigation.mainReference?.sessionId
    if (id === main) return
    try {
      if (id === undefined) navigation.clearMain()
      else navigation.openSession(id)
    } catch (error) {
      if (!again) return report(String(error))
      // A Session created a moment ago is not in the page's list yet.
      sessions.refresh().then(() => { if (shown === id) follow(false) }, () => undefined)
    }
  }

  const adopt = (ctx) => ctx.inject(['uiWorkspace', 'sessions'], (ready) => {
    const service = ready.get('uiWorkspace')
    if (typeof service?.openSession !== 'function' || typeof service.clearMain !== 'function') {
      return report('its navigation service has no openSession or clearMain')
    }
    // An aborted restoration is never tried again.
    service.restorationNavigation = AbortSignal.abort()
    if (service.recentViews?.limit !== undefined) {
      service.recentViews.limit = { getSnapshot: () => 0, subscribe: () => () => undefined }
    }
    navigation = service
    sessions = ready.get('sessions')
    follow(true)
    return () => { navigation = undefined }
  })

  const NO_ISOLATION = Object.freeze({ script: false, style: false })
  const isolate = (ctx) => {
    const modules = ctx.get('modules')
    if (typeof modules?.activeRecords !== 'function') return
    const records = modules.activeRecords.bind(modules)
    modules.activeRecords = function * () {
      for (const record of records()) {
        record.isolation ??= NO_ISOLATION
        yield record
      }
    }
  }

  // The start is under way and does not report what failed; this waits for its end.
  const tryAgain = (ctx) => { ctx.get('modules')?.entries?.retry?.().catch(() => undefined) }

  let awaited = false
  const awaitList = (ctx) => {
    if (awaited || full) return
    awaited = true
    ctx.inject(['sessions'], (ready) => {
      const service = ready.get('sessions')
      const { list } = service
      const refresh = service.refresh.bind(service)
      const missing = () => list.getSnapshot().phase === 'pending'
      service.refresh = async () => {
        await refresh()
        if (missing()) {
          await new Promise((resolve) => {
            const leave = list.subscribe(() => {
              if (missing()) return
              leave()
              resolve()
            })
          })
        }
        // A read already under way may be older than the window's Session.
        if (shown !== undefined && !Object.hasOwn(list.getSnapshot().byId, shown)) await refresh()
      }
    })
  }

  const PLUGIN_MANAGER = '@deepseek-ai/dsh-client-ui-plugin-manager'
  const openPlugins = (view) => (id) => { tell({ kind: 'openPlugins', target: { view, id } }) }
  const pluginNavigation = { openList: () => { openPlugins('list')() }, openBundle: openPlugins('bundle'), openItem: openPlugins('item') }
  const navigatePlugins = (ctx) => {
    // A plugin that asks for the package itself brings it, and its service.
    if (ctx.get('modules')?.manifest?.plugins?.some(row => row.id === PLUGIN_MANAGER)) return
    ctx.inject(['remoteAccess'], ready => ready.remoteAccess.whenAccess('pluginManager/listBundles', () => {
      const withdraw = ready.reflect.provide('pluginNavigation', pluginNavigation)
      return () => { void withdraw() }
    }))
  }

  const followSettings = (ctx) => ctx.inject(['remote', 'remoteAccess'], ready => ready.remoteAccess.whenAccess('pluginEvents/follow', () => {
    const entries = ctx.get('modules')?.entries
    const remote = ready.get('remote')
    if (!(entries?.synced instanceof Map) || typeof remote?.openRemoteStream !== 'function') {
      return tell({ kind: 'slotError', key: 'settings', message: 'changed plugin settings do not reach this page', abdicated: false })
    }
    const latest = new Map()
    // What the window held back starts from the list the page was loaded with.
    const sync = entries.sync.bind(entries)
    entries.sync = graph => sync({ ...graph, entries: graph.entries.map(row => latest.has(row.id) ? { ...row, config: latest.get(row.id) } : row) })
    const stream = remote.$stream({
      name: 'Plugin settings',
      open: signal => remote.openRemoteStream('pluginEvents/follow', { args: {} }, signal),
      ended: () => Object.assign(new Error('Plugin settings ended'), { code: 'gateway/carrier-lost' }),
    })
    const read = async () => {
      for await (const item of stream) {
        item.accept()
        for (const { id, config = {} } of item.value.graph?.entries ?? []) {
          latest.set(id, config)
          entries.synced.get(id)?.update(config)
        }
      }
    }
    read().catch((error) => { tell({ kind: 'slotError', key: 'settings', message: `changed plugin settings are not followed: ${error}`, abdicated: false }) })
    return () => { void stream.dispose() }
  }))

  const slim = !full
  const ADAPTED = {
    '@deepseek-ai/dsh-client-ui-workspace': { after: full ? (ctx) => { window.__dshFullPage?.adopt(ctx) } : adopt },
    '@deepseek-ai/dsh-client-ui-file-drag': { before: () => { window.__dshFileDrag?.lend() }, after: () => { window.__dshFileDrag?.takeBack() } },
    '@deepseek-ai/dsh-client-ui-renderer': {
      before: isolate,
      after: (ctx, require) => {
        window.__dshToolViews?.adopt(ctx, require)
        if (slim) {
          window.__dshSidePanel?.adopt(ctx)
          navigatePlugins(ctx)
          followSettings(ctx)
        }
        tryAgain(ctx)
      },
    },
    [PLUGIN_MANAGER]: { after: (ctx) => {
      if (slim) ctx.inject(['pluginNavigation'], (ready) => { Object.assign(ready.get('pluginNavigation'), pluginNavigation) })
    } },
  }
  // Copies, as a bundle's export object may be frozen.
  const withSettings = (exports) => {
    if (typeof exports !== 'object' || exports === null) return exports
    const given = { ...exports }
    if (typeof exports.apply === 'function') {
      given.apply = function (ctx, config = ctx.fiber?.effectiveConfig) { return exports.apply.call(this, ctx, config) }
    }
    if (typeof exports.default?.apply === 'function' && typeof exports.default === 'object') given.default = withSettings(exports.default)
    return given
  }

  const seen = new WeakSet()
  const observed = (registration) => {
    const parts = window.__dshPageParts
    if (parts !== undefined && registration.id === parts.id && registration.chunk === undefined && !seen.has(registration)) {
      const completed = { ...registration, factory: (...needs) => parts.complete(registration.factory(...needs), needs[0]) }
      seen.add(completed)
      return completed
    }
    if (registration.chunk !== undefined || seen.has(registration)) return registration
    if (!registration.id.startsWith('@deepseek-ai/')) {
      const plugin = { ...registration, factory: (...needs) => withSettings(registration.factory(...needs)) }
      seen.add(plugin)
      return plugin
    }
    const adapter = Object.hasOwn(ADAPTED, registration.id) ? ADAPTED[registration.id] : undefined
    if (adapter === undefined) return registration
    const adapted = { ...registration, factory: (...needs) => {
      const exports = registration.factory(...needs)
      if (typeof exports?.apply !== 'function') return exports
      const apply = function (ctx, ...rest) {
        // First, since what the adapters start asks for the list as well.
        awaitList(ctx)
        adapter.before?.(ctx)
        const result = exports.apply.call(this, ctx, ...rest)
        adapter.after?.(ctx, needs[0])
        return result
      }
      return new Proxy(exports, { get: (target, key) => key === 'apply' ? apply : Reflect.get(target, key) })
    } }
    seen.add(adapted)
    return adapted
  }

  // The page replaces `load` once its module system takes over the queue.
  const watched = new WeakSet()
  const watch = (value) => {
    if (typeof value?.load !== 'function' || watched.has(value)) return
    watched.add(value)
    const observe = (load) => (registration) => load.call(value, observed(registration))
    let load = observe(value.load)
    Object.defineProperty(value, 'load', {
      configurable: true,
      get: () => load,
      set: (next) => { load = observe(next) },
    })
  }

  // A plugin's own script may define this property again, before the page sets
  // it, to change the loader as well. Both see the loader then.
  const define = Object.defineProperty
  let loader
  define(window, '__ModuleLoader__', {
    configurable: true,
    get: () => loader,
    set: (value) => {
      loader = value
      watch(value)
    },
  })
  Object.defineProperty = function defineProperty(target, key, descriptor) {
    if (target !== window || key !== '__ModuleLoader__') return define(target, key, descriptor)
    if (typeof descriptor?.set !== 'function') {
      watch(descriptor?.value)
      return define(target, key, descriptor)
    }
    const { set } = descriptor
    return define(target, key, { ...descriptor, set (value) {
      watch(value)
      return set.call(this, value)
    } })
  }

  window.__dshFollowSession = (id) => {
    shown = id
    follow(true)
    window.__dshToolViews?.follow(id)
  }
}
