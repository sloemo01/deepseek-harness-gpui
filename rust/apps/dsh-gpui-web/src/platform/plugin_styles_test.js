// A style written for Chromium reaches WebKit with the names WebKit knows.
const assert = require('node:assert/strict')

const inserted = []
class CSSStyleDeclaration {}
class CSSImportRule {}
// Rules as WebKit reads them: it drops the plain names.
const parse = (text) => [...text.matchAll(/([^{}]*)\{((?:[^{}]|\{[^}]*\})*)\}/g)].map(([, name, body]) => {
  if (name.startsWith('@media')) return { name, cssRules: parse(body) }
  const values = new Map()
  for (const [, key, value, important] of body.matchAll(/([-\w]+)\s*:\s*([^;!]+?)\s*(!important)?(?:;|$)/g)) {
    if (!['user-select', 'box-decoration-break'].includes(key)) values.set(key, [value, important ? 'important' : ''])
  }
  return { name, values, style: {
    getPropertyValue: (key) => values.get(key)?.[0] ?? '',
    getPropertyPriority: (key) => values.get(key)?.[1] ?? '',
    setProperty: (key, value, priority) => values.set(key, [value, priority]),
  } }
})
let sheets = 0
class CSSStyleSheet {
  constructor () { sheets += 1 }
  insertRule (text, index) { inserted.push([text, index]); return 0 }
  replaceSync (text) { this.cssRules = parse(text.replace(/@import[^;]*;/g, '')) }
  replace (text) { inserted.push([text]) }
}
class CSSGroupingRule { insertRule (text) { inserted.push([text]) } }
let heard
let restyled
class MutationObserver {
  constructor (listener) { this.listener = listener }
  observe (_, options) {
    if (options.childList) heard = this.listener
    else restyled = this.listener
  }
  takeRecords () { return [] }
}
const menus = []
const page = { getElementsByTagName: (name) => name === 'select' ? menus : [] }
const start = () => new Function('CSSStyleDeclaration', 'CSSStyleSheet', 'CSSGroupingRule', 'CSSImportRule', 'MutationObserver', 'document', 'getComputedStyle', `(${PAGE_STYLES})()`)(
  CSSStyleDeclaration, CSSStyleSheet, CSSGroupingRule, CSSImportRule, MutationObserver, page, (node) => node.look)
start()

const style = (text) => ({
  localName: 'style',
  get textContent () { return text },
  set textContent (value) { assert.fail(`the text of a style is its plugin's: ${value}`) },
  sheet: { cssRules: [...(text.match(/@import[^;]*;/g) ?? []).map(() => new CSSImportRule()), ...parse(text.replace(/@import[^;]*;/g, ''))] },
})
const said = (rules) => rules.filter((rule) => !(rule instanceof CSSImportRule))
  .map((rule) => rule.cssRules ? [rule.name, said(rule.cssRules)] : [rule.name, Object.fromEntries(rule.values)])
const added = (node) => { heard([{ target: { localName: 'head' }, addedNodes: [node] }]); return said(node.sheet.cssRules) }

const buttons = style('.a{color:red;user-select:none}.b{user-select: text !important;top:0}')
const [first] = buttons.sheet.cssRules
assert.deepEqual(added(buttons), [
  ['.a', { color: ['red', ''], '-webkit-user-select': ['none', ''] }],
  ['.b', { top: ['0', ''], '-webkit-user-select': ['text', 'important'] }],
])
assert.equal(buttons.sheet.cssRules[0], first, 'a plugin that keeps a rule still holds the one in use')
assert.deepEqual(added(style('code{box-decoration-break:clone}')), [['code', { '-webkit-box-decoration-break': ['clone', ''] }]])
assert.deepEqual(added(style('@import url(x.css);@media print{.a{top:0}.b{user-select:none}}')), [
  ['@media print', [['.a', { top: ['0', ''] }], ['.b', { '-webkit-user-select': ['none', ''] }]]],
])

const before = sheets
assert.deepEqual(added(style('.a{-webkit-user-select:none;--my-user-select:none}')), [['.a', { '-webkit-user-select': ['none', ''], '--my-user-select': ['none', ''] }]])
heard([{ target: { localName: 'head' }, addedNodes: [{ localName: 'style', textContent: '.a{user-select:none}', sheet: null }] }])
assert.equal(sheets, before, 'a style that needs nothing, or has no rules, is left alone')

// A plugin may draw its styles inside its own part, change them later, or
// move them: the browser reads the text again each time.
const inner = style('.c{user-select:none}')
heard([{ target: { localName: 'div' }, addedNodes: [{ localName: 'div', firstElementChild: inner, getElementsByTagName: (name) => name === 'style' ? [inner] : [] }, { data: 'text' }] }])
assert.deepEqual(said(inner.sheet.cssRules), [['.c', { '-webkit-user-select': ['none', ''] }]])
inner.sheet = { cssRules: parse('.c{user-select:none}') }
heard([{ target: inner, addedNodes: [{}] }])
assert.deepEqual(said(inner.sheet.cssRules), [['.c', { '-webkit-user-select': ['none', ''] }]])
const once = sheets
heard([{ target: { localName: 'head' }, addedNodes: [inner] }, { target: inner, addedNodes: [{}] }])
assert.equal(sheets, once + 1, 'a style is completed once for all that happened to it')

new CSSStyleSheet().insertRule('.d{user-select:none}', 3)
new CSSGroupingRule().insertRule('.e{top:0}')
assert.deepEqual(inserted, [['.d{-webkit-user-select:none;user-select:none}', 3], ['.e{top:0}']])

const inline = new CSSStyleDeclaration()
inline.userSelect = 'none'
assert.equal(inline.webkitUserSelect, 'none')
inline.webkitBoxDecorationBreak = 'clone'
assert.equal(inline.boxDecorationBreak, 'clone')

// WebKit gives a menu it draws no padding; ours keeps the plugin's.
const menu = (own, more) => {
  const marks = new Map()
  const drawn = () => own.appearance !== 'none' && !(marks.has('data-dsh-menu') && own.sheet !== false)
  const node = {
    localName: 'select', multiple: false, size: 0, own, marks, room: {}, ...more,
    setAttribute: (name, value) => marks.set(name, value),
    removeAttribute: (name) => { marks.delete(name) },
    style: { setProperty: (name, value) => { node.room[name.slice(11)] = value } },
    look: { get appearance () { return drawn() ? 'auto' : 'none' } },
  }
  for (const [at, side] of ['Top', 'Bottom', 'InlineStart', 'InlineEnd'].entries()) {
    Object.defineProperty(node.look, `padding${side}`, { get: () => drawn() ? '0px' : own.padding[at] })
  }
  return node
}
const mark = (node) => node.marks.get('data-dsh-menu')
const speed = menu({ padding: ['4px', '5px', '10px', '12px'] })
heard([{ target: { localName: 'div' }, addedNodes: [{ localName: 'label', firstElementChild: speed, getElementsByTagName: (name) => name === 'select' ? [speed] : [] }] }])
assert.equal(mark(speed), 'placed')
assert.deepEqual(speed.room, { top: '4px', bottom: '5px', start: '10px', end: '12px' })
speed.own.padding = ['1px', '1px', '2px', '2px']
restyled([{ target: speed }, { target: speed }])
assert.deepEqual(speed.room, { top: '1px', bottom: '1px', start: '2px', end: '2px' })
for (const [own, more, why] of [
  [{ appearance: 'none', padding: ['4px'] }, {}, 'a menu with an arrow of its own'],
  [{ padding: ['4px'] }, { multiple: true }, 'a list'],
  [{ padding: ['4px'] }, { size: 5 }, 'a list by its size'],
  [{ padding: ['4px'], sheet: false }, {}, 'a page without our style sheet'],
]) {
  const other = menu(own, more)
  heard([{ target: { localName: 'div' }, addedNodes: [other] }])
  assert.equal(mark(other), undefined, why)
}
// Styles may come after the menu they are for.
menus.push(speed)
speed.own.appearance = 'none'
added(style('.speed{appearance:none}'))
assert.equal(mark(speed), undefined)

// An engine that knows the plain name is left alone.
heard = undefined
start()
assert.equal(heard, undefined)
