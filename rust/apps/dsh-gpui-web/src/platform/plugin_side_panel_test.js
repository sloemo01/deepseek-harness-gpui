const assert = require('node:assert/strict')
const vm = require('node:vm')

const NOTHING = { session: 'one', expanded: false, tabs: [], active: undefined }
const TYPES = [
  { id: 'dsh-board/tab', kind: 'board', title: () => 'Board' },
  { id: 'browser-builtin', kind: 'browser', multiple: true, title: () => 'Browser' },
  { id: 'dsh-cad/drawing', kind: 'drawing', claims: /^dsh-resource:.*\.dwg$/, canOpen: address => address.endsWith('.dwg'), title: () => 'Drawing' },
]

/** The page's sidebar service as a plugin finds it, and what the window heard. */
const page = (shown, guide = []) => {
  const told = []
  let changed
  const side = { openTab () { throw new Error('opens the hidden sidebar') }, mounted: 'kept' }
  const candidates = address => TYPES.filter(type => type.claims?.test(address))
  const services = { sidebarRight: side, sidebarRightTabs: { get: kind => TYPES.find(type => type.kind === kind), entries: () => TYPES, guide: () => guide, candidates, subscribe: (listener) => { changed = listener } } }
  const window = { webkit: { messageHandlers: { dshBridge: { postMessage: text => told.push(JSON.parse(text)) } } } }
  vm.runInNewContext(`(${PAGE_SIDE_PANEL})(shown)`, { window, shown })
  const main = { page: null, ended: 0 }
  services.layout = {
    panels: { selectPanel (id) { main.page = id } },
    beginNavigation () { main.ended++ },
    selectPanel (id) {
      if (id !== null && id !== 'im') throw new Error(`layout.selectPanel: main panel "${id}" is not registered`)
      this.beginNavigation()
      this.panels.selectPanel(id)
    },
    toggleSidebar () { throw new Error('moves the hidden sidebar') },
  }
  window.__dshSidePanel.adopt({ inject: (names, ready) => ready({ get: name => services[name] }) })
  const heard = names => told.filter(({ call }) => (call.do === 'types') === names).map(({ kind, call }) => { assert.equal(kind, 'sidebar'); return call })
  const calls = () => { const list = heard(false); told.length = 0; return list }
  return { side, calls, layout: services.layout, main, names: () => heard(true), change: () => changed(), show: window.__dshSidePanel.show }
}
const plain = value => JSON.parse(JSON.stringify(value))

// A button that opens its tab and closes it again, as dsh-progress-union's.
{
  const { side, calls } = page(NOTHING)
  const press = () => {
    const active = side.active()
    if (active?.kind !== 'board') return side.openTab('board')
    side.close(active.id)
    if (side.isExpanded()) side.toggleExpanded()
  }
  press()
  assert.equal(side.isExpanded(), true)
  assert.deepEqual(plain(side.active()), { id: 'gpui:dsh-board/tab', kind: 'board', contentId: 'sidebar://board', title: 'Board' })
  press()
  assert.equal(side.isExpanded(), false)
  assert.equal(side.active(), undefined)
  assert.deepEqual(calls(), [
    { do: 'open', kind: 'board', providerId: 'dsh-board/tab', options: {} },
    { do: 'close', id: 'gpui:dsh-board/tab' },
  ])
  assert.equal(side.mounted, 'kept')
}

// One that hides the sidebar and keeps the tab, as dsh-session-superagent's.
// The window opened this tab from its Start page and knows no type for it.
{
  const { side, calls, show } = page(NOTHING)
  show({ session: 'one', expanded: true, active: 'gpui:dsh-board/tab', tabs: [{ id: 'gpui:dsh-board/tab', plugin: 'dsh-board/tab', title: 'Board' }] })
  const [tab] = side.tabsIn('one')
  assert.equal(tab.kind, 'board')
  assert.deepEqual(plain(side.tabsIn('two')), [])
  side.hide(tab.id)
  side.hide(tab.id)
  assert.equal(side.isExpanded(), false)
  side.openTab('board')
  assert.equal(side.tabsIn('one').length, 1)
  assert.equal(side.isExpanded(), true)
  assert.deepEqual(calls().map(call => call.do), ['expand', 'open'])
}

// Tabs that may be open several times, what the window has itself, and options.
{
  const { side, calls } = page(NOTHING)
  side.openTab('browser', { params: { url: 'https://a.example' } })
  side.openTab('files')
  assert.deepEqual(calls(), [
    { do: 'open', kind: 'browser', providerId: 'browser-builtin', options: { params: { url: 'https://a.example' } } },
    { do: 'open', kind: 'files', options: {} },
  ])
}

// Files and subagents' chats are the window's, unless a plugin claims the address.
{
  const { side, calls } = page(NOTHING)
  const chat = 'dsh-resource://subagentchat/session/kid?parent=one&mode=continuable'
  side.openResource(chat, { kind: 'subagentchat', preferNewPane: true })
  assert.equal(side.isExpanded(), true)
  assert.equal(side.active().kind, 'subagentchat')
  side.openResource('dsh-resource://file/session/one/notes.md')
  assert.deepEqual([side.active().kind, side.active().title], ['text', 'notes.md'])
  side.openResource('dsh-resource://file/session/one/plan.dwg')
  assert.deepEqual(calls().map(({ kind, providerId, address }) => [kind, providerId, address]), [
    ['subagentchat', undefined, chat],
    ['text', undefined, 'dsh-resource://file/session/one/notes.md'],
    ['drawing', 'dsh-cad/drawing', 'dsh-resource://file/session/one/plan.dwg'],
  ])
  for (const [address, options, message] of [
    ['dsh-resource://nobody/x', undefined, 'sidebarRight: no registered tab type claims "dsh-resource://nobody/x"'],
    ['https://a.example', { kind: 'text' }, 'sidebarRight: no registered tab type claims "https://a.example"'],
    ['dsh-resource://file/session/one/a.md', { kind: 'nobody' }, 'sidebarRight: no tab type is registered as "nobody"'],
    ['dsh-resource://file/session/one/a.md', { kind: 'drawing' }, 'sidebarRight: tab type "drawing" refuses "dsh-resource://file/session/one/a.md"'],
  ]) assert.throws(() => side.openResource(address, options), { message })
  assert.equal(side.active().kind, 'drawing')
  assert.deepEqual(calls(), [])
}

// What the window writes on tabs and cards, told again only when it changed.
{
  let title = 'Board'
  const guide = [
    { providerId: 'dsh-board/tab', id: 'open', title: () => title, description: () => 'All tasks' },
    { providerId: 'dsh-cad/drawing', id: 'new', title: () => { throw new Error('no name') } },
  ]
  const { names, change, show } = page(NOTHING, guide)
  const told = board => ({
    do: 'types',
    titles: { 'dsh-board/tab': 'Board', 'browser-builtin': 'Browser', 'dsh-cad/drawing': 'Drawing' },
    cards: [{ id: 'dsh-board/tab', title: board, description: 'All tasks' }, { id: 'dsh-cad/drawing' }],
  })
  show(NOTHING)
  change()
  assert.deepEqual(names(), [told('Board')])
  title = 'Tafel'
  show(NOTHING)
  assert.deepEqual(names(), [told('Board'), told('Tafel')])
}

// A button that opens the plugin's page, as dsh-qqbot's, and one back to the chat.
{
  const { calls, layout, main, show } = page(NOTHING)
  layout.selectPanel('im')
  assert.equal(main.page, 'im')
  show({ ...NOTHING, page: 'im' })
  assert.equal(main.ended, 1)
  // The person opens the Plugins page, which this page has no part of.
  show({ ...NOTHING, page: 'plugins' })
  assert.deepEqual([main.page, main.ended], ['plugins', 2])
  layout.selectPanel(null)
  assert.equal(main.page, null)
  layout.selectPanel('schedules')
  assert.equal(main.page, 'schedules')
  assert.throws(() => layout.selectPanel('nobody'), { message: 'layout.selectPanel: main panel "nobody" is not registered' })
  // The window could not open it.
  show(NOTHING)
  assert.equal(main.page, null)
  layout.toggleSidebar()
  assert.deepEqual(calls(), [{ do: 'page', id: 'im' }, { do: 'page', id: null }, { do: 'page', id: 'schedules' }, { do: 'toggleSidebar' }])
}

// A tab opened in the background, and brought to the front later.
{
  const { side, calls, show } = page(NOTHING)
  show({ session: 'one', expanded: false, active: 'start', tabs: [{ id: 'start', kind: 'guide', title: 'Start' }] })
  side.openTab('board', { openMode: 'background-lazy' })
  assert.deepEqual([side.isExpanded(), side.active().id, side.tabsIn('one').length], [false, 'start', 2])
  side.focus('gpui:dsh-board/tab', { reveal: true })
  assert.deepEqual([side.isExpanded(), side.active().kind], [true, 'board'])
  assert.deepEqual(calls(), [
    { do: 'open', kind: 'board', providerId: 'dsh-board/tab', options: { openMode: 'background-lazy' } },
    { do: 'focus', id: 'gpui:dsh-board/tab', reveal: true },
  ])
}

// The window's own tabs stay behind too, and `replaceTab` takes a tab's place.
{
  const { side, show } = page(NOTHING)
  show({ session: 'one', expanded: false, active: 'start', tabs: [{ id: 'start', kind: 'guide', title: 'Start' }] })
  side.openTab('files', { openMode: 'background-lazy' })
  assert.deepEqual([side.isExpanded(), side.active().id], [false, 'start'])
  side.openTab('board', { replaceTab: 'start', openMode: 'background-lazy' })
  assert.deepEqual([side.isExpanded(), side.active().kind], [true, 'board'])
  assert.deepEqual(plain(side.tabsIn('one')).map(tab => tab.id), ['gpui:files', 'gpui:dsh-board/tab'])
}

// The original's own refusals; plugins read them.
{
  const { side, calls, show } = page(NOTHING)
  assert.throws(() => side.openTab('nobody'), { message: 'sidebarRight: no tab type is registered as "nobody"' })
  show({ session: 'one', expanded: true, active: 'start', tabs: [{ id: 'start', kind: 'guide', title: 'Start' }] })
  side.close('start')
  assert.equal(side.isExpanded(), true)
  show({ expanded: true, tabs: [] })
  for (const call of [() => side.openTab('board'), () => side.toggleExpanded(), () => side.close('start')]) {
    assert.throws(call, { message: 'sidebarRight: no session surface is mounted' })
  }
  assert.equal(side.isExpanded(), false)
  assert.equal(side.active(), undefined)
  assert.deepEqual(calls(), [])
}
