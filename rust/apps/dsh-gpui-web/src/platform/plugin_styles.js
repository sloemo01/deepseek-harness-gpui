// Runs before the page's own scripts. The client and its plugins write their
// styles for Chromium. WebKit knows two of the properties they use only by a
// prefixed name and ignores the plain one; every style that enters the page
// gets the prefixed name as well.
() => {
  const ROOT = CSSStyleDeclaration.prototype
  if ('userSelect' in ROOT) return
  const plain = /(?<![-\w])(user-select|box-decoration-break)\s*:[^;}]+/g
  const both = (text) => String(text).replace(plain, (declaration) => `-webkit-${declaration};${declaration}`)

  // `style.userSelect`, which is also how React writes it.
  for (const name of ['userSelect', 'boxDecorationBreak']) {
    const prefixed = `webkit${name[0].toUpperCase()}${name.slice(1)}`
    Object.defineProperty(ROOT, name, {
      configurable: true,
      enumerable: true,
      get () { return this[prefixed] },
      set (value) { this[prefixed] = value },
    })
  }

  for (const [owner, name] of [
    [CSSStyleSheet.prototype, 'insertRule'], [CSSStyleSheet.prototype, 'replaceSync'], [CSSStyleSheet.prototype, 'replace'],
    [CSSGroupingRule.prototype, 'insertRule'],
  ]) {
    const genuine = owner[name]
    owner[name] = function (text, ...rest) { return genuine.call(this, both(text), ...rest) }
  }

  // The text of a style stays as its plugin wrote it: some compare it before
  // they change the rules behind it. A sheet of our own, whose text gets both
  // names above, tells which rules lack one.
  const named = new RegExp(plain.source)
  const NAMES = ['-webkit-user-select', '-webkit-box-decoration-break']
  const add = (rules, full) => {
    // A sheet made by a script has no imports.
    const own = [...rules].filter((rule) => !(rule instanceof CSSImportRule))
    if (own.length !== full.length) return
    own.forEach((rule, at) => {
      const { style, cssRules } = full[at]
      for (const name of style ? NAMES : []) {
        const value = style.getPropertyValue(name)
        if (value) rule.style.setProperty(name, value, style.getPropertyPriority(name))
      }
      if (cssRules) add(rule.cssRules, cssRules)
    })
  }
  const complete = ({ sheet, textContent }) => {
    if (!sheet || !named.test(textContent)) return
    const full = new CSSStyleSheet()
    full.replaceSync(textContent)
    add(sheet.cssRules, full.cssRules)
  }

  // A menu that leaves its arrow to the browser: `controls.css` draws it, with
  // the padding the plugin gave the menu and room for the arrow behind it.
  const MENU = 'data-dsh-menu'
  const place = (select) => {
    select.removeAttribute(MENU)
    if (select.multiple || select.size > 1) return
    const look = getComputedStyle(select)
    if (look.appearance !== 'auto') return
    select.setAttribute(MENU, 'bare')
    if (look.appearance === 'auto') return select.removeAttribute(MENU)
    const room = [look.paddingTop, look.paddingBottom, look.paddingInlineStart, look.paddingInlineEnd]
    for (const [at, side] of ['top', 'bottom', 'start', 'end'].entries()) select.style.setProperty(`--dsh-menu-${side}`, room[at])
    select.setAttribute(MENU, 'placed')
  }
  const styled = new MutationObserver((records) => {
    new Set(records.map(({ target }) => target)).forEach(place)
    styled.takeRecords()
  })
  const arrive = (select) => {
    place(select)
    styled.observe(select, { attributes: true, attributeFilter: ['class', 'style', 'multiple', 'size'] })
    styled.takeRecords()
  }

  new MutationObserver((records) => {
    const styles = new Set()
    const menus = new Set()
    for (const { target, addedNodes } of records) {
      if (target.localName === 'style') styles.add(target)
      for (const node of addedNodes) {
        if (node.localName === 'style') styles.add(node)
        else if (node.localName === 'select') menus.add(node)
        else if (node.firstElementChild) {
          for (const style of node.getElementsByTagName('style')) styles.add(style)
          for (const select of node.getElementsByTagName('select')) menus.add(select)
        }
      }
    }
    styles.forEach(complete)
    if (styles.size) for (const select of document.getElementsByTagName('select')) menus.add(select)
    menus.forEach(arrive)
  }).observe(document, { childList: true, subtree: true })
}
