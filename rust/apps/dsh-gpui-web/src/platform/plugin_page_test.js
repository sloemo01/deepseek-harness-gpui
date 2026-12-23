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
  const page = vm.createContext({ AbortSignal })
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
  const page = vm.createContext({ AbortSignal, told: [] })
  vm.runInContext('globalThis.window = globalThis; window.webkit = { messageHandlers: { dshBridge: { postMessage: (text) => { told.push(JSON.parse(text)) } } } }', page)
  vm.runInContext(`(${PAGE_START})(undefined, ${full})`, page)
  page.plugins = plugins
  vm.runInContext(`
    const queue = []
    window.__ModuleLoader__ = { load: (registration) => { queue.push(registration) } }
    globalThis.retries = 0
    globalThis.services = {}
    globalThis.allowed = undefined
    const modules = {
      * activeRecords () {},
      manifest: { plugins: plugins.map(id => ({ id })) },
      entries: { retry: async () => { retries += 1 } },
    }
    const remoteAccess = { whenAccess: (action, install) => { allowed = action; return install() } }
    const ctx = {
      get: (name) => services[name] ?? (name === 'modules' ? modules : undefined),
      remoteAccess,
      reflect: { provide: (name, value) => { services[name] = value; return async () => { delete services[name] } } },
      inject: (names, ready) => {
        waiting.push(() => {
          if (names.some(name => name !== 'remoteAccess' && services[name] === undefined)) return false
          globalThis.withdraw = ready(ctx)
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
  assert.equal(page.allowed, 'pluginManager/listBundles')
  vm.runInContext(`services.pluginNavigation.openList(); services.pluginNavigation.openBundle('dsh-a'); services.pluginNavigation.openItem('ui-cua')`, page)
  assert.deepEqual(JSON.parse(JSON.stringify(page.told)), [
    { kind: 'openPlugins', target: { view: 'list' } },
    { kind: 'openPlugins', target: { view: 'bundle', id: 'dsh-a' } },
    { kind: 'openPlugins', target: { view: 'item', id: 'ui-cua' } },
  ])
  vm.runInContext('withdraw()', page)
  assert.equal(page.services.pluginNavigation, undefined)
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
  const page = vm.createContext({ console, window: {} })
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
;(async () => {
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
