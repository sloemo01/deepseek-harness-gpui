// Runs in the plugin page before its own scripts, and adapts some client
// packages as they load.
//
// Navigation: the window owns which Session is open. The page's own navigation
// would reopen the one it showed last, put its right sidebar on that one, and
// keep up to ten recent Sessions loaded. It gets the window's Session instead,
// and a plugin that opens or starts a chat asks the window for it.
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
// File drag and the Browser tab: `file_drag.js` of the web view, and
// `plugin_guests.js`, give the page that can own the window the desktop shell's
// bridge for that one package.
//
// Parts: `plugin_page_parts.js` completes the page's own ui-primitives.
//
// Settings: in the original `dsh-client-hmr` gives the page parts settings that
// change while the page is open. This page leaves that package out, as its list
// would start what the window holds back; the script takes the settings alone.
// The page's own scripts start a plugin's part without its settings, so the
// script hands them over from the part's context.
//
// Desktop shell: the page gets the values of the original's shell that plugins
// look for. They take them for the sign of the desktop app, so the browser
// version, which has neither in the original, goes without (`desktop`).
(shown, full = false, desktop = false) => {
  let navigation
  let sessions
  // Whether the page is taking over the window's Session.
  let following = false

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
    following = true
    try {
      const go = () => { if (id === undefined) navigation.clearMain(); else navigation.openSession(id) }
      // The original's navigation also shows the chat in place of a page, which
      // the window has done or not.
      if (window.__dshSidePanel === undefined) go()
      else window.__dshSidePanel.keepPage(go)
    } catch (error) {
      if (!again) return report(String(error))
      // A Session created a moment ago is not in the page's list yet.
      sessions.refresh().then(() => { if (shown === id) follow(false) }, () => undefined)
    } finally {
      following = false
    }
  }

  // What a plugin opens through `ctx.uiWorkspace` is also the page's Session at
  // once, since the plugin may use it in the next line. The text a new chat
  // starts with goes to the window's message box.
  const lendNavigation = (service) => {
    const { replaceMain, clearMain, startSession } = service
    if (typeof replaceMain !== 'function' || typeof startSession !== 'function') return report('its navigation service has no replaceMain or startSession')
    const ask = (call) => { tell({ kind: 'sidebar', call: { do: 'chat', ...call } }) }
    let draft
    let starting = false
    service.prepareDraft = (_, { prompt, whenDraftExists, clearPreviousDraft }) => {
      draft = { prompt, existing: whenDraftExists ?? (clearPreviousDraft === true ? 'replace' : 'keep') }
    }
    service.replaceMain = (target, signal, panel, ...rest) => {
      const before = service.mainReference
      draft = undefined
      replaceMain.call(service, target, signal, panel, ...rest)
      const now = service.mainReference
      if (following || panel !== 'reveal' || now === before) return
      ask({ id: now.sessionId, address: typeof target === 'string' ? undefined : target, draft })
    }
    service.startSession = (...options) => {
      starting = true
      try { startSession.apply(service, options) } finally { starting = false }
    }
    // Without a workspace to start in, the original shows its New Session page.
    service.clearMain = () => {
      clearMain.call(service)
      if (starting) ask({})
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
    lendNavigation(service)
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

  // Opens the window's Settings dialog on the page of a `settings.section` id.
  // On the original's page the settings of 0.4 bring the service themselves,
  // for the dialog there.
  const SETTINGS = '@deepseek-ai/dsh-client-ui-settings-general'
  const settingsNavigation = { open: (target) => { tell({ kind: 'openSettings', section: String(target?.section ?? '') }) } }
  const navigateSettings = (ctx) => {
    if (ctx.get('settingsNavigation') !== undefined) return
    if (full && ctx.get('modules')?.manifest?.plugins?.some(row => row.id === SETTINGS)) return
    ctx.inject(['remoteAccess'], ready => ready.remoteAccess.whenAccess('settings/describe', () => {
      const withdraw = ready.reflect.provide('settingsNavigation', settingsNavigation)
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

  // WebKit lets go of a file field that only its own listeners refer to, its
  // panel open or not, and the page never hears what the person chose. The page
  // has one panel at a time.
  let choosing
  const click = HTMLElement.prototype.click
  HTMLElement.prototype.click = function () {
    if (this?.type === 'file') choosing = this
    click.call(this)
  }

  // Fixed and there from the start, as Electron's bridge makes them.
  const give = (name, value) => { Object.defineProperty(window, name, { enumerable: true, value: Object.freeze(value) }) }

  // The Host opens the folder dialog. The original's shell is ready at any time,
  // so a plugin that asks before the page is waits for it.
  const DIALOG_WAIT = 15_000
  let dialogs
  let dialogsCame = () => undefined
  const dialogsReady = () => dialogs !== undefined ? Promise.resolve() : new Promise((resolve, reject) => {
    const late = setTimeout(() => { reject(new Error('The folder dialog is not ready yet')) }, DIALOG_WAIT)
    dialogsCame = () => { clearTimeout(late); resolve() }
  })
  let picking
  const pick = () => picking ??= dialogsReady()
    .then(async () => await dialogs.pickDirectory() ?? null)
    .finally(() => { picking = undefined })
  const lendDialogs = ctx => ctx.inject(['uiWorkspace'], (ready) => {
    dialogs = ready.get('uiWorkspace')
    dialogsCame()
    return () => { dialogs = undefined }
  })
  if (desktop) give('__DSH_DIRECTORY_PICKER__', { pick })
  // What plugins' scripts find where they ask for `dshDesktop`
  // (`rename_desktop_sign` in `dsh-client-modules`).
  if (desktop) give('__dshPluginDesktop', { protocolVersion: 1 })

  // Where a file lies that the person dropped, chose or pasted. WebKit does not
  // say, so the window hands over the list right before the page gets the files
  // (`webkit/shell/paths.rs`), and a file is known in it by what WebKit does
  // say: its time in whole seconds, no size of a folder, and a package, which is
  // a folder, as the archive it makes of it. Right before a full second WebKit
  // says now that one, now the next.
  const LIST_KEPT = 60_000
  const LIST_MOST = 1024
  const lendPaths = () => {
    let listed = []
    const known = new WeakMap()
    const nameOf = Object.getOwnPropertyDescriptor(File.prototype, 'name').get
    const second = time => Math.trunc(time / 1000)
    const around = (modified, time) => second(modified - 1) === second(time) || second(modified + 1) === second(time)
    // Of two that look the same, neither.
    const only = paths => new Set(paths).size === 1 ? paths[0] : ''

    const find = (file, name) => {
      const inside = file.webkitRelativePath
      if (inside) {
        // One of the files of a chosen folder.
        const end = inside.indexOf('/')
        const folder = inside.slice(0, end).normalize()
        return only(listed.filter(row => row.directory && row.name === folder).map(({ path }) => path + inside.slice(end)))
      }
      const named = listed.filter(row => row.name === name || (row.directory && `${row.name}.zip` === name))
      if (named.length === 0) return ''
      // Once for all of them, since WebKit may say another time when asked again.
      const { size, lastModified } = file
      return only(named.filter(row => (row.directory || row.size === size) && around(row.modified, lastModified)).map(({ path }) => path))
    }
    const pathFor = (file) => {
      // Refuses what is no file, as the original's does.
      const name = nameOf.call(file).normalize()
      const path = known.get(file) ?? find(file, name)
      if (path !== '') known.set(file, path)
      return path
    }

    Object.defineProperty(window, '__dshHostFiles', { value: (files) => {
      const rows = new Set(files.map(row => ({ ...row, name: row.name.normalize() })))
      listed = [...listed, ...rows].slice(-LIST_MOST)
      setTimeout(() => { listed = listed.filter(row => !rows.has(row)) }, LIST_KEPT)
    } })
    // A plugin may ask long after the list is gone, or the file has changed.
    const note = ({ dataTransfer, clipboardData, target }) => {
      if (listed.length === 0) return
      const files = (dataTransfer ?? clipboardData ?? target)?.files
      if (files instanceof FileList) for (const file of files) pathFor(file)
    }
    for (const type of ['drop', 'change', 'paste']) window.addEventListener(type, note, true)
    give('__DSH_HOST_PATHS__', { pathFor })
  }
  if (desktop) lendPaths()

  // The window draws a copy of each entry a plugin adds, and makes it anew on
  // every change of the slot. The entry may declare slots of its own, which
  // would go with each copy, and what other plugins added there with them. So
  // they stay with the plugin's entry, and the copy only draws them.
  const COPIES = 'gpui.bridge.'
  const keepDeclared = (ctx) => ctx.inject(['slots'], (ready) => {
    const service = Object.getPrototypeOf(ready.get('slots'))
    const { register } = service
    service.register = function (options, component) {
      const { children, ...rest } = options
      const { name } = options
      const copied = children !== undefined && name.startsWith(COPIES)
        && this.entries(name.slice(COPIES.length)).some(entry => entry.component === component && entry.children === children)
      if (!copied) return register.call(this, options, component)
      const before = this.entries(name)
      const dispose = register.call(this, rest, component)
      const copy = this.entries(name).find(entry => !before.includes(entry))
      // Read once more when the copy is gone, to end what it declares.
      Object.defineProperty(copy, 'children', { get: () => ready.get('slots').entries(name).includes(copy) ? children : undefined })
      return dispose
    }
  })

  const slim = !full
  const ADAPTED = {
    '@deepseek-ai/dsh-client-ui-workspace': { after: (ctx) => {
      if (desktop) lendDialogs(ctx)
      if (full) window.__dshFullPage?.adopt(ctx)
      else adopt(ctx)
    } },
    '@deepseek-ai/dsh-client-ui-file-drag': { before: () => { window.__dshFileDrag?.lend() }, after: () => { window.__dshFileDrag?.takeBack() } },
    '@deepseek-ai/dsh-client-ui-sidebar-browser': { before: () => { window.__dshGuests?.lend() }, after: (ctx) => { window.__dshGuests?.takeBack(); window.__dshGuests?.adopt(ctx) } },
    '@deepseek-ai/dsh-client-ui-renderer': {
      before: isolate,
      after: (ctx, require) => {
        window.__dshToolViews?.adopt(ctx, require)
        if (slim) {
          keepDeclared(ctx)
          window.__dshSidePanel?.adopt(ctx)
          navigatePlugins(ctx)
          followSettings(ctx)
        }
        navigateSettings(ctx)
        tryAgain(ctx)
      },
    },
    [PLUGIN_MANAGER]: { after: (ctx) => {
      if (slim) ctx.inject(['pluginNavigation'], (ready) => { Object.assign(ready.get('pluginNavigation'), pluginNavigation) })
    } },
  }
  // 0.4.0 joins the parts of a service's name with a colon instead of a dot,
  // and names the timer `std:timer`. The page has the earlier names.
  const earlierName = (name) => {
    if (typeof name !== 'string' || !name.includes(':')) return name
    return name === 'std:timer' ? 'timer' : name.replaceAll(':', '.')
  }
  const earlierNames = (inject) => Array.isArray(inject) ? inject.map(earlierName)
    : Object.fromEntries(Object.entries(inject).map(([name, config]) => [earlierName(name), config]))
  const renamed = new WeakSet()
  const acceptNewerNames = (ctx) => {
    const root = ctx[Symbol.for('cordis.root')]
    const services = root?.reflect
    if (typeof services?._getImpl !== 'function' || renamed.has(root)) return
    renamed.add(root)
    // The list of a new plugin or `ctx.inject()` can still change here.
    root.on('internal/plugin', ({ inject }) => {
      for (const name of Object.keys(inject ?? {})) {
        const earlier = earlierName(name)
        if (earlier === name) continue
        inject[earlier] ??= inject[name]
        delete inject[name]
      }
    })
    const translate = (owner, members) => {
      for (const member of members) {
        const call = owner[member]
        owner[member] = function (name, ...rest) { return call.call(this, earlierName(name), ...rest) }
      }
    }
    translate(Object.getPrototypeOf(services), ['provide', 'set', 'accessor', '_getImpl'])
    translate(Object.getPrototypeOf(root), ['isolate', 'intercept'])
    // `ctx['remote:settings']`. The timer's own `ctx.timeout()` reads
    // `ctx['std:timer']` as well.
    const traps = services.constructor.handler
    for (const trap of ['get', 'set', 'has']) {
      const call = traps[trap]
      traps[trap] = (target, name, ...rest) => call(target, earlierName(name), ...rest)
    }
    services.accessor('std', { get () {
      return new Proxy({}, { get: (_, name) => typeof name === 'string' ? this.get(`std:${name}`) : undefined })
    } })
  }

  // Copies, as a bundle's export object may be frozen.
  const withSettings = (exports) => {
    if (typeof exports !== 'object' || exports === null) return exports
    const given = { ...exports }
    if (typeof exports.inject === 'object' && exports.inject !== null) given.inject = earlierNames(exports.inject)
    if (typeof exports.apply === 'function') {
      given.apply = function (ctx, config = ctx.fiber?.effectiveConfig) {
        acceptNewerNames(ctx)
        return exports.apply.call(this, ctx, config)
      }
    }
    if (typeof exports.default?.apply === 'function' && typeof exports.default === 'object') given.default = withSettings(exports.default)
    return given
  }

  // The page's own `cordis` is older than the packages that load there.
  const CORDIS = '@deepseek-ai/cordis'
  const normalizeServiceName = name => name.replaceAll('.', ':')
  const completeCordis = (exports) => {
    if (exports === null || typeof exports !== 'object' || 'normalizeServiceName' in exports) return exports
    return Object.defineProperties({}, {
      ...Object.getOwnPropertyDescriptors(exports),
      normalizeServiceName: { value: normalizeServiceName, enumerable: true, configurable: true },
    })
  }

  const seen = new WeakSet()
  const observed = (registration) => {
    if (registration.id === CORDIS && registration.chunk === undefined && !seen.has(registration)) {
      const completed = { ...registration, factory: (...needs) => completeCordis(registration.factory(...needs)) }
      seen.add(completed)
      return completed
    }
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
        acceptNewerNames(ctx)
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
