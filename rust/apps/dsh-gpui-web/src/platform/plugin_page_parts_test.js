// Packages newer than the page's own ui-primitives find the parts it lacks.
const assert = require('node:assert/strict')
const vm = require('node:vm')

const ICONS = [
  { glyph: 'enable-fill', size: 16, width: 1, height: 1, regular: '<svg/>', medium: '<svg/>' },
]
const page = vm.createContext({
  told: [],
  timers: [],
  setTimeout: (run) => page.timers.push(run),
  clearTimeout: (id) => { page.timers[id - 1] = undefined },
  document: { getElementById: () => null, createElement: () => ({}), head: { append (style) { page.css = style.textContent } } },
})
vm.runInContext('globalThis.window = globalThis', page)
vm.runInContext(`(${PAGE_PARTS})(${JSON.stringify(ICONS)})`, page)

// Just enough of React to call one component or hook again and again.
let cells = []
let next = 0
let changed = false
const useState = (initial) => {
  const at = next++
  if (!(at in cells)) cells[at] = initial
  return [cells[at], (value) => {
    const to = typeof value === 'function' ? value(cells[at]) : value
    if (Object.is(to, cells[at])) return
    cells[at] = to
    changed = true
  }]
}
const useEffect = (run, needs) => {
  const at = next++
  const before = cells[at]
  if (before !== undefined && before.needs.every((need, ix) => Object.is(need, needs[ix]))) return
  before?.end?.()
  cells[at] = { needs, end: run() }
}
const react = {
  createElement: (type, props, ...children) => ({ type, props: { ...props, children } }),
  useCallback: run => run,
  useEffect,
  useId: () => ':r1:',
  useState,
}
const render = (run) => {
  for (;;) {
    next = 0
    changed = false
    const drawn = run()
    if (!changed) return drawn
  }
}
const fresh = () => { cells = []; page.timers.length = 0 }
const wait = () => { for (const run of page.timers.splice(0)) run?.() }
const words = node => Array.isArray(node) ? node.map(words).join('') : typeof node === 'string' ? node : words(node?.props?.children ?? '')
const find = (node, type) => Array.isArray(node) ? node.map(child => find(child, type)).find(Boolean)
  : node?.type === type ? node : node?.props ? find(node.props.children, type) : undefined

const Toast = () => null
const Button = () => null
const Reference = () => null
const Globe = () => null
const old = Object.freeze({
  Toast, Button,
  StateDot: () => null,
  IconWarningOutlineRegular: () => null,
  IconChevronDownOutlineRegular: () => null,
  ReferenceIconRegular: Reference,
  IconGlobeOutlineRegular: Globe,
  InspectButton: 'the page has this one',
  ICON_SYMBOLS: {},
})
const parts = page.__dshPageParts.complete(old, () => react)
assert.equal(page.told.length, 0)
assert.equal(parts.Toast, Toast)
assert.equal(parts.InspectButton, 'the page has this one')
assert.equal(typeof parts.IconEnableFillMedium, 'function')

// A Browser tab as a reference has an icon; the others stay the page's.
assert.equal(parts.ReferenceIconRegular({ kind: 'browser-tab', size: 14 }).type, Globe)
assert.equal(parts.ReferenceIconRegular({ kind: 'file', size: 14 }).type, Reference)

// The message of a failed read stays while a retry runs, and only a retry that fails too says so.
{
  fresh()
  let message = 'No connection'
  let loading = false
  let retries = 0
  const notice = () => render(() => parts.useRetryNotice(message, loading, () => { retries += 1; loading = true; message = undefined }))
  assert.deepEqual({ ...notice(), onRetry: 0 }, { message, retryBusy: false, retryFailed: false, onRetry: 0 })
  notice().onRetry()
  assert.deepEqual({ ...notice(), onRetry: 0 }, { message: 'No connection', retryBusy: true, retryFailed: false, onRetry: 0 })
  loading = false
  message = 'No connection'
  assert.equal(notice().retryBusy, true, 'a quick answer does not flicker')
  wait()
  assert.deepEqual({ ...notice(), onRetry: 0 }, { message, retryBusy: false, retryFailed: true, onRetry: 0 })
  notice().onRetry()
  loading = false
  message = undefined
  assert.deepEqual({ ...notice(), onRetry: 0 }, { message: undefined, retryBusy: false, retryFailed: false, onRetry: 0 })
  assert.equal(retries, 2)
}

{
  fresh()
  const shown = props => render(() => parts.FailureNotice({ message: 'No connection', retryLabel: 'Retry', onRetry () {}, ...props }))
  assert.equal(words(shown({})).startsWith('No connection'), true)
  assert.equal(shown({ 'data-row': true }).props['data-row'], true)
  assert.equal(find(shown({}), Toast), undefined)
  assert.equal(find(shown({ retryFailed: true }), Toast).props.text, 'No connection')
  assert.equal(find(shown({ retryBusy: true }), Button).props.disabled, true)
  assert.equal(find(shown({ onRetry: undefined }), Button), undefined)
  find(shown({ children: 'Details' }), 'button').props.onClick()
  assert.equal(find(shown({ children: 'Details' }), 'button').props['aria-expanded'], true)
  assert.match(page.css, /\.dsh-part-notice\{/)
}

// The choices of a menu stay while its retry runs, and its own row is no choice.
{
  fresh()
  const picked = []
  const items = [{ id: 'a' }, { id: ':r1:' }]
  const retry = { failed: true, loading: false, message: 'No list', retryLabel: 'Retry', loadingLabel: 'Loading', onRetry: () => { picked.push('retry') } }
  const menu = (rows, state) => render(() => parts.useRetryMenu(rows, id => { picked.push(id) }, state))
  assert.deepEqual(Object.keys(menu(items)), ['items', 'onSelect'])
  const failed = menu(items, retry)
  assert.equal(failed.footer[0].id, ':r1:-')
  assert.equal(words(failed.footer[0].label).startsWith('No list'), true)
  failed.onSelect('a')
  failed.onSelect(':r1:-')
  const during = menu([], { ...retry, failed: false, loading: true })
  assert.equal(during.items, items)
  assert.equal(during.footer[0].disabled, true)
  during.onSelect(':r1:-')
  assert.deepEqual(picked, ['a', 'retry'])
  wait()
  assert.equal(menu([], { ...retry, failed: false }).footer, undefined)
}
