// A plugin's own script may take the module loader's place on `window` before
// the page sets it. The page still has to complete the renderer's records.
const assert = require('node:assert/strict')
const vm = require('node:vm')

const TAKEOVERS = {
  none: '',
  // Drops the accessor it finds.
  replaced: `{
    let stored
    Object.defineProperty(window, '__ModuleLoader__', {
      configurable: true,
      get: () => stored,
      set: (value) => {
        value.changed = true
        stored = value
        Object.defineProperty(window, '__ModuleLoader__', { configurable: true, writable: true, value: stored })
      },
    })
  }`,
  // Calls the accessor it finds.
  chained: `{
    const before = Object.getOwnPropertyDescriptor(window, '__ModuleLoader__')
    Object.defineProperty(window, '__ModuleLoader__', {
      configurable: true,
      get: () => before.get.call(window),
      set: (value) => { before.set.call(window, value); value.changed = true },
    })
  }`,
}

for (const [name, takeover] of Object.entries(TAKEOVERS)) {
  const page = vm.createContext({ HTMLElement: class { click () { return this } }, AbortSignal })
  vm.runInContext('globalThis.window = globalThis', page)
  vm.runInContext(`(${PAGE_START})(undefined, true)`, page)
  vm.runInContext(takeover, page)
  vm.runInContext(`
    const queue = []
    window.__ModuleLoader__ = { load: (registration) => { queue.push(registration) } }
    window.__ModuleLoader__.load({ id: '@deepseek-ai/dsh-client-ui-renderer', factory: () => ({
      apply (ctx) { globalThis.records = [...ctx.get('modules').activeRecords()] },
    }) })
    const modules = { * activeRecords () { yield {} } }
    queue[0].factory().apply({ get: () => modules })
    globalThis.loads = queue.length
  `, page)
  assert.equal(page.loads, 1, name)
  assert.equal(page.records[0].isolation?.style, false, name)
  assert.equal(page.__ModuleLoader__.changed, name === 'none' ? undefined : true, name)
}

// Loads the renderer into a page of its own, with what the page's module system
// and access gate would give it, and returns what it did.
const started = (full, plugins = []) => {
  const page = vm.createContext({ HTMLElement: class { click () { return this } }, AbortSignal, told: [] })
  vm.runInContext('globalThis.window = globalThis; window.webkit = { messageHandlers: { dshBridge: { postMessage: (text) => { told.push(JSON.parse(text)) } } } }', page)
  vm.runInContext(`(${PAGE_START})(undefined, ${full})`, page)
  page.plugins = plugins
  vm.runInContext(`
    const queue = []
    window.__ModuleLoader__ = { load: (registration) => { queue.push(registration) } }
    globalThis.retries = 0
    globalThis.services = {}
    globalThis.allowed = []
    const ends = []
    globalThis.withdraw = () => { for (const end of ends.splice(0)) end() }
    const modules = {
      * activeRecords () {},
      manifest: { plugins: plugins.map(id => ({ id })) },
      entries: { retry: async () => { retries += 1 } },
    }
    const remoteAccess = { whenAccess: (action, install) => { allowed.push(action); return install() } }
    const ctx = {
      get: (name) => services[name] ?? (name === 'modules' ? modules : undefined),
      remoteAccess,
      reflect: { provide: (name, value) => { services[name] = value; return async () => { delete services[name] } } },
      inject: (names, ready) => {
        waiting.push(() => {
          if (names.some(name => name !== 'remoteAccess' && services[name] === undefined)) return false
          const end = ready(ctx)
          if (typeof end === 'function') ends.push(end)
          return true
        })
        settle()
      },
    }
    // Whoever waits for a service gets it in the order they asked.
    let waiting = []
    globalThis.settle = () => { waiting = waiting.filter(start => !start()) }
    const listeners = new Set()
    globalThis.phase = 'pending'
    globalThis.byId = {}
    globalThis.answers = []
    globalThis.arrive = () => { phase = 'ready'; for (const listener of listeners) listener() }
    globalThis.watching = () => listeners.size
    const sessions = {
      list: {
        getSnapshot: () => ({ phase, byId }),
        subscribe: (listener) => { listeners.add(listener); return () => { listeners.delete(listener) } },
      },
      refresh: async () => { byId = answers.shift() ?? byId },
    }
    window.__dshToolViews = { follow: () => undefined, adopt: (ctx) => { ctx.inject(['sessions'], (ready) => {
      ready.get('sessions').refresh().then(() => { globalThis.read = phase })
    }) } }
    for (const id of ['@deepseek-ai/dsh-client-ui-renderer', ...plugins]) {
      window.__ModuleLoader__.load({ id, factory: () => ({ apply (ctx) {
        if (id === '@deepseek-ai/dsh-client-ui-plugin-manager') ctx.reflect.provide('pluginNavigation', { openList () { throw new Error('opens the hidden page') } })
        if (id === '@deepseek-ai/dsh-api-session-controller') {
          services.sessions = sessions
          settle()
        }
      } }) })
    }
    for (const registration of queue) registration.factory().apply(ctx)
  `, page)
  return page
}

// What fails because it is early is tried again.
for (const full of [false, true]) assert.equal(started(full).retries, 1)

// Plugins reach the window's Plugins page, for whoever may list the plugins.
{
  const page = started(false)
  assert.ok(page.allowed.includes('pluginManager/listBundles'))
  vm.runInContext(`services.pluginNavigation.openList(); services.pluginNavigation.openBundle('dsh-a'); services.pluginNavigation.openItem('ui-cua')`, page)
  assert.deepEqual(JSON.parse(JSON.stringify(page.told)), [
    { kind: 'openPlugins', target: { view: 'list' } },
    { kind: 'openPlugins', target: { view: 'bundle', id: 'dsh-a' } },
    { kind: 'openPlugins', target: { view: 'item', id: 'ui-cua' } },
  ])
  vm.runInContext('withdraw()', page)
  assert.equal(page.services.pluginNavigation, undefined)
}

// They open the window's Settings dialog on a page, beside either kind of page,
// for whoever may read the settings. The settings of 0.4 bring the service on
// the original's page, and a second one would keep them from starting.
const SETTINGS = '@deepseek-ai/dsh-client-ui-settings-general'
assert.deepEqual([...started(true, [SETTINGS]).allowed], [])
for (const [full, plugins] of [[false, []], [false, [SETTINGS]], [true, []]]) {
  const page = started(full, plugins)
  assert.ok(page.allowed.includes('settings/describe'))
  vm.runInContext(`services.settingsNavigation.open({ section: 'models' }); services.settingsNavigation.open()`, page)
  assert.deepEqual(JSON.parse(JSON.stringify(page.told)), [
    { kind: 'openSettings', section: 'models' },
    { kind: 'openSettings', section: '' },
  ])
  vm.runInContext('withdraw()', page)
  assert.equal(page.services.settingsNavigation, undefined)
}

// The page's `cordis` gets the function that packages of 0.4 take from there,
// and stays the same otherwise.
for (const newer of [false, true]) {
  const page = started(false)
  vm.runInContext(`
    class Context {}
    const own = () => 'own'
    const cordis = Object.freeze({ Context, get Service () { return Context }${newer ? ', normalizeServiceName: own' : ''} })
    window.__ModuleLoader__.load({ id: '@deepseek-ai/cordis', factory: () => cordis })
    const given = queue.at(-1).factory()
    globalThis.same = given.Context === Context && given.Service === Context
    globalThis.name = given.normalizeServiceName('remote.settings')
  `, page)
  assert.deepEqual([page.same, page.name], [true, newer ? 'own' : 'remote:settings'])
}

// A plugin made for 0.4.0 names its services in the newer way.
{
  const page = started(false)
  vm.runInContext(`
    const store = { 'remote.settings': 'settings', timer: 'timer' }
    const accessors = {}
    class Services {
      static handler = {
        get: (target, name, ctx) => typeof name === 'symbol' || name in target ? target[name] : name in accessors ? accessors[name].get.call(ctx) : store[name],
        set: (target, name, value) => { store[name] = value; return true },
        has: (target, name) => name in target || name in store,
      }
      _getImpl (name) { return store[name] }
      provide (name, value) { store[name] = value }
      set (name, value) { store[name] = value }
      accessor (name, options) { accessors[name] = options }
    }
    class Context {
      isolate (name) { return name }
      intercept (name, config) { return [name, config] }
    }
    const reflect = new Services()
    const heard = []
    const root = Object.assign(new Context(), { reflect, on: (name, listener) => { heard.push([name, listener]) } })
    const newer = new Proxy({ get: name => reflect._getImpl(name), [Symbol.for('cordis.root')]: root }, Services.handler)
    const load = (inject) => {
      window.__ModuleLoader__.load({ id: 'dsh-newer', factory: () => ({ inject, apply: ctx => [ctx.get('remote:settings'), ctx.std.timer, ctx.std.other] }) })
      return queue.at(-1).factory()
    }
    globalThis.names = [load(['remote', 'remote:settings', 'std:timer']).inject, load({ 'remote:settings': { a: 1 } }).inject]
    globalThis.got = [load(['remote']).apply(newer), load(['remote']).apply(newer)]
    globalThis.hooks = heard.map(([name]) => name)
    reflect.provide('own:part', 1)
    globalThis.own = [newer.get('own:part'), newer.get('own.part'), reflect.set('own:part', 2), newer.get('own:part')]
    globalThis.read = [newer['remote:settings'], newer['std:timer'], newer['remote.settings'], 'own:part' in newer, 'own:other' in newer]
    newer['own:part'] = 3
    globalThis.written = newer.get('own.part')
    reflect.accessor('own:reader', { get () { return this['std:timer'] } })
    globalThis.accessed = [newer['own:reader'], newer['own.reader']]
    globalThis.apart = [root.isolate('remote:settings'), root.intercept('std:timer', 1)]
    globalThis.nested = { inject: { 'remote:settings': 1, 'std:timer': null, remote: 2 } }
    heard[0][1](nested)
    heard[0][1]({ inject: undefined })
  `, page)
  const plain = value => JSON.parse(JSON.stringify(value))
  assert.deepEqual(plain(page.names), [['remote', 'remote.settings', 'timer'], { 'remote.settings': { a: 1 } }])
  assert.deepEqual(plain(page.got), [['settings', 'timer', null], ['settings', 'timer', null]])
  assert.deepEqual(plain(page.hooks), ['internal/plugin'])
  assert.deepEqual(plain(page.own), [1, 1, null, 2])
  assert.deepEqual(plain(page.read), ['settings', 'timer', 'settings', true, false])
  assert.equal(page.written, 3)
  assert.deepEqual(plain(page.accessed), ['timer', 'timer'])
  assert.deepEqual(plain(page.apart), ['remote.settings', ['timer', 1]])
  assert.deepEqual(plain(page.nested.inject), { remote: 2, 'remote.settings': 1, timer: null })
}

// Also where a plugin brought the original's package along.
{
  const page = started(false, ['@deepseek-ai/dsh-client-ui-plugin-manager'])
  vm.runInContext('services.pluginNavigation.openList()', page)
  assert.equal(page.told[0].kind, 'openPlugins')
}
assert.equal(started(true).services.pluginNavigation, undefined)

// The parts of the page get settings that change, and nothing else of the list:
// what the window holds back does not start, and starts with them later.
const settings = async (page) => {
  vm.runInContext(`
    globalThis.given = {}
    globalThis.synced = []
    globalThis.frames = []
    let wake
    globalThis.tellPage = (entries) => { frames.push({ graph: { entries } }); wake?.() }
    const part = id => ({ update: (values) => { given[id] = values } })
    services.modules = {
      * activeRecords () {},
      manifest: { plugins: [] },
      entries: { retry: async () => undefined, sync: async (graph) => { synced.push(graph) }, synced: new Map([['a', part('a')]]) },
    }
    services.remote = {
      openRemoteStream: (endpoint, payload) => { globalThis.opened = [endpoint, payload]; return [] },
      $stream: ({ open }) => ({
        async * [Symbol.asyncIterator] () {
          open()
          for (;;) {
            while (frames.length > 0) yield { value: frames.shift(), accept: () => undefined }
            await new Promise((resolve) => { wake = resolve })
          }
        },
        dispose: async () => undefined,
      }),
    }
    settle()
    tellPage([{ id: 'a', config: { greeting: 'new' } }, { id: 'held', config: { size: 4 } }, { id: 'none' }])
  `, page)
  await new Promise((resolve) => { setTimeout(resolve) })
  const own = value => JSON.parse(JSON.stringify(value))
  assert.deepEqual(own(page.opened), ['pluginEvents/follow', { args: {} }])
  assert.deepEqual(own(page.given), { a: { greeting: 'new' } })
  assert.equal(page.synced.length, 0)
  vm.runInContext(`services.modules.entries.sync({ rev: 'r', entries: [{ id: 'a', config: { greeting: 'old' } }, { id: 'held', config: { size: 3 } }] })`, page)
  assert.deepEqual(own(page.synced), [{ rev: 'r', entries: [{ id: 'a', config: { greeting: 'new' } }, { id: 'held', config: { size: 4 } }] }])
}

// The page's own scripts start a plugin's part with its context alone. The part
// gets its settings all the same, whatever way it exports its start.
for (const full of [false, true]) {
  const page = vm.createContext({ HTMLElement: class { click () { return this } }, console, window: {} })
  page.window = page
  vm.runInContext(`(${PAGE_START})(undefined, ${full})`, page)
  const given = vm.runInContext(`
    const queue = []
    window.__ModuleLoader__ = { load: (registration) => { queue.push(registration) } }
    const given = {}
    const self = {}
    const part = (id) => ({ apply (ctx, config) { given[id] = [config, this === self] } })
    window.__ModuleLoader__.load({ id: 'plain', factory: () => part('plain') })
    window.__ModuleLoader__.load({ id: 'frozen', factory: () => Object.freeze({ name: 'frozen', ...part('frozen') }) })
    window.__ModuleLoader__.load({ id: 'default', factory: () => ({ default: part('default') }) })
    window.__ModuleLoader__.load({ id: 'asked', factory: () => part('asked') })
    const own = {}
    const start = ({ apply }, ...rest) => apply.call(self, { fiber: { effectiveConfig: own } }, ...rest)
    const [plain, frozen, second, asked] = queue.map((registration) => registration.factory())
    start(plain)
    start(frozen)
    start(second.default)
    start(asked, 'explicit')
    const func = () => {}
    window.__ModuleLoader__.load({ id: 'func', factory: () => func })
    ;({ own: Object.values(given).map(([config, self]) => [config === own ? 'own' : config, self]), name: frozen.name, func: queue.at(-1).factory() === func })
  `, page)
  assert.deepEqual(JSON.parse(JSON.stringify(given)), { own: [['own', true], ['own', true], ['own', true], ['explicit', true]], name: 'frozen', func: true })
}

// A read of the chats that found no connection is over once the chats are
// there, for the page's own scripts too, which wait for them longest.
const chats = async (full) => {
  const page = started(full, ['@deepseek-ai/dsh-api-session-controller'])
  await new Promise((resolve) => { setTimeout(resolve) })
  const early = page.read
  page.arrive()
  await new Promise((resolve) => { setTimeout(resolve) })
  assert.equal(page.watching(), 0)
  await page.services.sessions.refresh()
  return [early, page.read]
}

// A page of the Mac window, or of the browser version without `desktop`. Its
// `uiWorkspace` comes with `arrive`, and `answers` closes the open dialog.
const shelled = (full, desktop) => {
  const heard = {}
  const addEventListener = (type, listener) => { heard[type] = listener }
  class FileList extends Array {}
  const page = vm.createContext({ HTMLElement: class { click () { return this } }, AbortSignal, setTimeout, clearTimeout, File, FileList, addEventListener, heard })
  vm.runInContext('globalThis.window = globalThis', page)
  vm.runInContext(`(${PAGE_START})(undefined, ${full}, ${desktop})`, page)
  vm.runInContext(`
    const queue = []
    window.__ModuleLoader__ = { load: (registration) => { queue.push(registration) } }
    window.__ModuleLoader__.load({ id: '@deepseek-ai/dsh-client-ui-workspace', factory: () => ({ apply () {} }) })
    const waiting = []
    globalThis.dialogs = 0
    const uiWorkspace = { pickDirectory: () => { dialogs += 1; return new Promise((resolve, reject) => { globalThis.close = resolve; globalThis.fail = reject }) } }
    const ready = { get: (name) => ({ uiWorkspace })[name] }
    queue[0].factory().apply({ inject: (names, start) => { if (names.join() === 'uiWorkspace') waiting.push(start) }, get: () => undefined })
    globalThis.arrive = () => { globalThis.withdraw = waiting[0]?.(ready) }
  `, page)
  return page
}
const turn = () => new Promise((resolve) => { setTimeout(resolve) })

// The folder dialog of the desktop shell.
const folders = async (full) => {
  const page = shelled(full, true)
  const { pick } = page.__DSH_DIRECTORY_PICKER__
  assert.throws(() => { 'use strict'; page.__DSH_DIRECTORY_PICKER__.pick = undefined }, /read only/)
  // Asked for before the page can: it opens as soon as that is there, once.
  const early = pick()
  assert.equal(pick(), early)
  await turn()
  assert.equal(page.dialogs, 0)
  page.arrive()
  await turn()
  assert.equal(pick(), early)
  assert.equal(page.dialogs, 1)
  page.close('/Users/me/a b')
  assert.equal(await early, '/Users/me/a b')
  for (const nothing of [null, undefined]) {
    const next = pick()
    await turn()
    page.close(nothing)
    assert.equal(await next, null)
  }
  const failing = pick()
  await turn()
  page.fail(new Error('no dialog'))
  await assert.rejects(failing, /no dialog/)
  assert.equal(page.dialogs, 4)
  // The service went away with its package, and did not come back.
  page.withdraw()
  page.setTimeout = (late) => { queueMicrotask(late) }
  await assert.rejects(pick(), /not ready yet/)
  assert.equal(page.dialogs, 4)
}

for (const full of [false, true]) {
  const page = shelled(full, false)
  page.arrive()
  for (const name of ['__DSH_DIRECTORY_PICKER__', '__DSH_HOST_PATHS__', '__dshHostFiles', '__dshPluginDesktop']) {
    assert.equal(name in page, false, 'the browser version has no desktop shell')
  }
}

// Where the files lie that the person gave the page. The window hands over a
// list first; the files are what WebKit makes of its entries.
for (const full of [false, true]) {
  const page = shelled(full, true)
  const { pathFor } = page.__DSH_HOST_PATHS__
  const timers = []
  page.setTimeout = (run) => { timers.push(run) }
  const file = (name, size, lastModified, inside) => {
    const made = new File(['x'.repeat(size)], name, { lastModified })
    if (inside !== undefined) Object.defineProperty(made, 'webkitRelativePath', { value: inside })
    return made
  }
  const row = (path, size, modified, directory = false) => ({ path, name: path.split('/').at(-1), size, modified, directory })
  const AT = 1700000000000
  assert.equal(pathFor(file('a.txt', 5, AT)), '', 'nobody gave the page anything')
  page.__dshHostFiles([
    row('/Users/me/a.txt', 5, AT + 999),
    row('/Users/me/e\u0301.txt', 1, AT),
    row('/Users/me/src', 96, AT + 1, true),
    row('/Users/me/Pack.app', 96, AT, true),
    row('/Users/me/one/same.txt', 3, AT),
    row('/Users/me/two/same.txt', 3, AT + 5),
    row('/Users/me/one/twin', 64, AT, true),
    row('/Users/me/two/twin', 64, AT, true),
    row('/Users/me/edge.txt', 1, AT + 999),
    row('/Users/me/early.txt', 1, AT + 990),
    row('/Users/me/one/restless.txt', 1, AT + 999),
    row('/Users/me/two/restless.txt', 1, AT + 999),
  ])
  // Asked again, WebKit names the other second.
  const restless = file('restless.txt', 1, AT)
  let asked = 0
  Object.defineProperty(restless, 'lastModified', { get: () => AT + 1000 * (asked++ % 2) })
  const cases = [
    ['a file', file('a.txt', 5, AT), '/Users/me/a.txt'],
    ['a letter spelled in another way', file('\u00e9.txt', 1, AT), '/Users/me/e\u0301.txt'],
    ['a folder', file('src', 0, AT), '/Users/me/src'],
    ['a package', file('Pack.app.zip', 1393, AT), '/Users/me/Pack.app'],
    ['a file in a chosen folder', file('in.txt', 1, 7, 'src/sub/in.txt'), '/Users/me/src/sub/in.txt'],
    ['a file in another folder', file('in.txt', 1, 7, 'lib/sub/in.txt'), ''],
    ['another name', file('b.txt', 5, AT), ''],
    ['another size', file('a.txt', 6, AT), ''],
    ['another time', file('a.txt', 5, AT + 2000), ''],
    ['a time right before a full second', file('edge.txt', 1, AT + 1000), '/Users/me/edge.txt'],
    ['a time not that close to it', file('early.txt', 1, AT + 1000), ''],
    ['two that look the same', file('same.txt', 3, AT), ''],
    ['two that look the same at an uncertain time', restless, ''],
    ['two folders that look the same', file('twin', 0, AT), ''],
    ['a file in one of those', file('in.txt', 1, 7, 'twin/in.txt'), ''],
  ]
  for (const [what, given, path] of cases) assert.equal(pathFor(given), path, what)
  assert.throws(() => pathFor({ name: 'a.txt', size: 5, lastModified: AT }), TypeError)
  assert.throws(() => pathFor(undefined), TypeError)

  // What came with an event is known from then on; the list is gone in a while.
  const files = names => page.FileList.from(names, name => file(name, 5, AT))
  const [dropped, chosen, pasted] = [files(['a.txt']), files(['a.txt']), files(['a.txt'])]
  page.heard.drop({ dataTransfer: { files: dropped }, target: {} })
  page.heard.change({ target: { files: chosen } })
  page.heard.paste({ clipboardData: { files: pasted }, target: {} })
  for (const event of [{ target: {} }, { target: { files: ['a.txt'] } }, { dataTransfer: null, target: null }]) page.heard.change(event)
  const late = file('a.txt', 5, AT)
  assert.equal(timers.length, 1)
  timers[0]()
  for (const [given] of [dropped, chosen, pasted]) assert.equal(pathFor(given), '/Users/me/a.txt')
  assert.equal(pathFor(late), '')

  // The page keeps the last ones only.
  page.__dshHostFiles([row('/old', 1, AT)])
  page.__dshHostFiles(Array.from({ length: 1024 }, (_, at) => row(`/new/${at}`, 1, AT)))
  assert.deepEqual([pathFor(file('old', 1, AT)), pathFor(file('0', 1, AT))], ['', '/new/0'])
}

// A plugin's navigation asks the window, and the window's own asks nothing back.
{
  const told = []
  const page = vm.createContext({ HTMLElement: class { click () { return this } }, AbortSignal, told, kept: 0 })
  vm.runInContext('globalThis.window = globalThis; window.webkit = { messageHandlers: { dshBridge: { postMessage: (text) => { told.push(JSON.parse(text)) } } } }; window.__dshSidePanel = { keepPage: (go) => { kept += 1; go() }, adopt () {} }', page)
  vm.runInContext(`(${PAGE_START})('shown', false)`, page)
  vm.runInContext(`
    const queue = []
    window.__ModuleLoader__ = { load: (registration) => { queue.push(registration) } }
    window.__ModuleLoader__.load({ id: '@deepseek-ai/dsh-client-ui-workspace', factory: () => ({ apply () {} }) })
    // As the original's service calls its own methods.
    globalThis.service = {
      workspace: 'home',
      openSession (target) { this.replaceMain(target, AbortSignal.any([]), 'reveal') },
      replaceMain (target, signal, panel, beforeOpen) {
        signal.throwIfAborted()
        beforeOpen?.(target)
        if (signal.aborted) return
        this.mainReference = { sessionId: target.childSessionId ?? target }
      },
      clearMain () { this.mainReference = undefined },
      startSession (workspace = this.workspace, options) {
        if (workspace === undefined) return this.clearMain()
        this.replaceMain('new', AbortSignal.any([]), 'reveal', options && (() => { this.prepareDraft('new', options) }))
      },
      prepareDraft () { throw new Error('the page has no message box on screen') },
    }
    const services = { uiWorkspace: service, sessions: { list: { getSnapshot: () => ({ phase: 'ready' }) }, refresh: async () => undefined } }
    queue[0].factory().apply({ get: name => services[name], inject: (names, start) => { if (names.every(name => name in services)) start({ get: name => services[name] }) } })
  `, page)
  const asked = (run) => { told.length = 0; run(page.service); return JSON.parse(JSON.stringify(told.filter(({ kind }) => kind === 'sidebar').map(({ call }) => call))) }
  assert.equal(page.service.mainReference.sessionId, 'shown')
  assert.deepEqual(asked(() => page.__dshFollowSession('other')), [])
  assert.deepEqual(asked(() => page.__dshFollowSession(undefined)), [])
  assert.equal(page.service.mainReference, undefined)
  assert.equal(page.kept, 3)
  assert.deepEqual(asked(service => service.openSession('mine')), [{ do: 'chat', id: 'mine' }])
  assert.equal(page.service.mainReference.sessionId, 'mine')
  const address = { parentSessionId: 'mine', childSessionId: 'child', mode: 'one-shot' }
  assert.deepEqual(asked(service => service.openSession(address)), [{ do: 'chat', id: 'child', address }])
  assert.deepEqual(asked(service => service.startSession('home', { prompt: 'Go' })), [{ do: 'chat', id: 'new', draft: { prompt: 'Go', existing: 'keep' } }])
  assert.deepEqual(asked(service => service.startSession('home', { clearPreviousDraft: true })), [{ do: 'chat', id: 'new', draft: { existing: 'replace' } }])
  // The text belongs to that one chat.
  assert.deepEqual(asked(service => service.startSession('home')), [{ do: 'chat', id: 'new' }])
  // A restored chat, one overtaken by another, and one that was archived.
  assert.deepEqual(asked(service => service.replaceMain('old', AbortSignal.any([]), 'preserve')), [])
  assert.deepEqual(asked((service) => {
    const late = new AbortController()
    service.replaceMain('late', late.signal, 'reveal', () => { late.abort() })
  }), [])
  assert.deepEqual(asked(service => service.clearMain()), [])
  assert.deepEqual(asked((service) => { service.workspace = undefined; service.startSession() }), [{ do: 'chat' }])
}

;(async () => {
  await folders(false)
  await folders(true)
  await settings(started(false))
  assert.deepEqual(await chats(false), [undefined, 'ready'])
  assert.deepEqual(await chats(true), ['pending', 'pending'])

  // The answer of a read under way may be older than the chat the window opened.
  const page = started(false, ['@deepseek-ai/dsh-api-session-controller'])
  page.arrive()
  page.__dshFollowSession('new')
  page.answers = [{ old: {} }, { old: {}, new: {} }, { left: {} }]
  await page.services.sessions.refresh()
  assert.deepEqual(Object.keys(page.byId), ['old', 'new'])
  // A chat that is there needs no second read, and one that is gone only one.
  page.answers = [{ new: {} }, { left: {} }]
  await page.services.sessions.refresh()
  assert.equal(page.answers.length, 1)
  page.answers = [{}, {}, {}]
  await page.services.sessions.refresh()
  assert.equal(page.answers.length, 1)
})().catch((error) => { console.error(error); process.exit(1) })

// A slot that a plugin's entry declares outlives the copies of that entry.
{
  const page = started(false)
  vm.runInContext(`
    class Slots {
      declared = new Map([['settings.section', []], ['gpui.bridge.settings.section', []], ['gpui.bridge.outlet', []]])
      entries (name) { return this.declared.get(name) ?? [] }
      register ({ name, children, ...options }, component) {
        const entry = { component, options, ...children === undefined ? {} : { children } }
        this.declared.set(name, [...this.entries(name), entry])
        for (const key of Object.keys(children ?? {})) this.declared.set(key, [])
        return () => {
          this.declared.set(name, this.entries(name).filter(other => other !== entry))
          for (const key of Object.keys(entry.children ?? {})) this.declared.delete(key)
        }
      }
    }
    globalThis.slots = services.slots = new Slots()
    settle()
  `, page)
  const { slots } = page
  const [section, children] = [() => 'section', { 'family.tab': { kind: 'list', scope: 'root' } }]
  const remove = slots.register({ name: 'settings.section', id: 'family', children }, section)
  slots.register({ name: 'family.tab', id: 'one' }, () => 'tab')
  const copy = () => slots.register({ name: 'gpui.bridge.settings.section', id: 'family', children, registrant: 'gpui-plugin-bridge' }, section)
  const first = copy()
  assert.equal(slots.entries('gpui.bridge.settings.section')[0].children, children, 'the copy draws them')
  first()
  copy()
  assert.deepEqual([...slots.entries('family.tab')].map(entry => entry.options.id), ['one'])
  remove()
  assert.equal(slots.declared.has('family.tab'), false)
  // What is no copy declares its own.
  slots.register({ name: 'gpui.bridge.outlet', id: 'bridge', children: { 'gpui.bridge.plugins.detail': {} } }, () => 'outlet')
  assert.equal(slots.declared.has('gpui.bridge.plugins.detail'), true)
}
