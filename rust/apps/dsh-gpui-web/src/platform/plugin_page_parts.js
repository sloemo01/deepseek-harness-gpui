// Runs in the plugin page before its own scripts. The packages that load there
// are newer than the page's own ui-primitives and take parts from it that it
// does not have; React gives up on whatever would draw one (error 130). They
// get them here, on the exports the packages see. A part the page does have is
// left as it is.
//
// `icons` are the glyphs the page lacks, with the artwork of the native window.
(icons) => {
  const PRIMITIVES = '@deepseek-ai/dsh-client-ui-primitives'

  // The rules of the stylesheets beside each part.
  const CSS = `
.dsh-part-inspect{display:inline-flex;align-self:flex-start;align-items:center;gap:4px;margin:4px 0 2px 4px;padding:2px 8px;border:.5px solid var(--dsw-alias-border-l3);border-radius:999px;corner-shape:round;background:var(--dsw-alias-bg-base);color:var(--dsw-alias-label-secondary);font-size:11px;line-height:16px;cursor:pointer;opacity:0;transition:opacity 100ms ease}
.dsh-part-inspect:focus-visible{opacity:1}
@media (hover:hover){[data-inspect-scope]:hover .dsh-part-inspect{opacity:1}.dsh-part-inspect:hover{background:var(--dsw-alias-interactive-bg-hover-solid);color:var(--dsw-alias-label-primary)}}
@media (hover:none){.dsh-part-inspect{opacity:1}}
.dsh-part-zone{position:fixed;z-index:72;box-sizing:border-box;display:flex;padding:8px;pointer-events:auto}
.dsh-part-zone[data-raised]{z-index:73}
.dsh-part-zone>div{display:flex;flex:1 1 auto;flex-direction:column;gap:8px;align-items:center;justify-content:center;min-width:0;padding:12px;overflow:hidden;color:var(--dsw-alias-label-tertiary);border:1.5px dashed var(--dsw-alias-border-l2);border-radius:var(--dsw-radius-lg);background:color-mix(in srgb,var(--dsw-alias-bg-base) 72%,transparent);backdrop-filter:blur(6px);transition:color 120ms ease-out,background-color 120ms ease-out,border-color 120ms ease-out;animation:dsh-part-zone-in 140ms ease-out}
.dsh-part-zone[data-quiet]:not([data-active])>div{visibility:hidden}
.dsh-part-zone[data-active]>div{color:var(--dsw-alias-label-secondary);background:linear-gradient(color-mix(in srgb,var(--dsw-alias-brand-primary-new-colorprimary-new-color) 8%,transparent)),color-mix(in srgb,var(--dsw-alias-bg-base) 72%,transparent);border-color:var(--dsw-alias-brand-primary-new-colorprimary-new-color)}
.dsh-part-zone>div svg{flex:none;width:20px;height:20px}
.dsh-part-zone span{max-width:100%;overflow:hidden;font-size:var(--dsh-content-font-size-secondary,13px);font-weight:500;line-height:1.4;text-overflow:ellipsis;white-space:nowrap}
.dsh-part-notice{box-sizing:border-box;display:flex;flex-wrap:wrap;align-items:center;gap:8px;padding:10px 12px;border-radius:var(--dsw-radius-md);background:var(--dsw-alias-bg-module-platform);color:var(--dsw-alias-label-secondary);font-size:12px;line-height:18px}
.dsh-part-notice-message{flex:1 1 112px;overflow-wrap:anywhere}
.dsh-part-notice-message:has(>.dsh-part-notice-toggle){flex-basis:100%;min-width:0}
.dsh-part-notice-toggle{display:flex;width:100%;justify-content:space-between;align-items:center;gap:8px;min-height:20px;overflow-wrap:anywhere;padding:0;border:0;background:transparent;font:inherit;color:inherit;text-align:start;text-wrap:pretty;word-break:auto-phrase;cursor:pointer}
.dsh-part-notice-toggle>svg{flex:none}
.dsh-part-notice-toggle[aria-expanded='true']>svg{transform:rotate(180deg)}
.dsh-part-notice-toggle:focus-visible{outline:var(--dsw-focus-ring-width) solid var(--dsw-focus-ring-color);outline-offset:2px;border-radius:var(--dsw-radius-xs)}
.dsh-part-notice-details{font-size:11px;line-height:16px;flex-basis:100%;min-width:0;overflow-wrap:anywhere}
.dsh-part-retry{display:grid;place-items:center}
.dsh-part-retry>*{grid-area:1/1}
.dsh-part-retry>span:first-child[aria-hidden='true']{visibility:hidden}
.dsh-part-feedback{display:flex;align-items:center;justify-content:space-between;gap:12px;font-size:12px;color:var(--dsw-alias-label-secondary)}
.dsh-part-feedback-message{white-space:normal;overflow-wrap:anywhere}
.dsh-part-feedback-action{flex:none;color:var(--dsw-alias-label-primary)}
button:disabled:has(.dsh-part-feedback){opacity:1;cursor:progress}
@keyframes dsh-part-zone-in{from{opacity:0}to{opacity:1}}
@media (prefers-reduced-motion:reduce){.dsh-part-inspect,.dsh-part-zone>div{transition:none;animation:none}}`

  const styled = () => {
    if (document.getElementById('dsh-page-parts') !== null) return
    const style = document.createElement('style')
    style.id = 'dsh-page-parts'
    style.textContent = CSS
    document.head.append(style)
  }

  const iconOf = (h, symbol, size, width, height) => ({ size: asked = size, className }) =>
    h('svg', { 'width': (asked * width) / height, 'height': asked, className, 'data-icon': symbol, 'aria-hidden': 'true' },
      h('use', { href: `#${symbol}` }))

  const inspectButton = (h, Icon) => ({ label, onClick, className }) => {
    styled()
    return h('button', { type: 'button', className: ['dsh-part-inspect', className].filter(Boolean).join(' '), onClick },
      Icon === undefined ? null : h(Icon), label)
  }

  const dropZone = ({ createElement: h, useEffect, useState }) => ({ rect, icon, label, quiet = false, raised = false, onDrop }) => {
    styled()
    const [zone, setZone] = useState(null)
    const [over, setOver] = useState(false)
    const [elsewhere, setElsewhere] = useState(false)
    useEffect(() => {
      if (zone === null) return undefined
      // Capture phase: a zone stops its own drag events before they reach the document.
      const track = (event) => {
        const under = event.target.closest?.('[data-drop-zone]')
        setElsewhere(under != null && under !== zone)
      }
      const doc = zone.ownerDocument
      doc.addEventListener('dragenter', track, true)
      doc.addEventListener('dragover', track, true)
      return () => {
        doc.removeEventListener('dragenter', track, true)
        doc.removeEventListener('dragover', track, true)
      }
    }, [zone])
    const accept = (event) => {
      event.preventDefault()
      event.stopPropagation()
      event.dataTransfer.dropEffect = 'copy'
      setOver(true)
    }
    return h('div', {
      'ref': setZone,
      'className': 'dsh-part-zone',
      'style': { left: rect.left, top: rect.top, width: rect.width, height: rect.height },
      'data-drop-zone': '',
      'data-active': over || undefined,
      'data-quiet': quiet || elsewhere || undefined,
      'data-raised': raised || undefined,
      'onDragEnter': accept,
      'onDragOver': accept,
      'onDragLeave': (event) => {
        if (!event.currentTarget.contains(event.relatedTarget)) setOver(false)
      },
      'onDrop': (event) => {
        event.preventDefault()
        event.stopPropagation()
        setOver(false)
        onDrop()
      },
    }, h('div', null, icon, h('span', null, label)))
  }

  // Keeps the width of the label while the request runs.
  const retryLabel = (h, StateDot) => ({ label, busy }) => h('span', { className: 'dsh-part-retry' },
    h('span', { 'aria-hidden': busy }, label), busy && h(StateDot, { state: 'ongoing', size: 13 }))

  // Holds the message of a failed read while a retry runs, and tells once that the retry failed too.
  const retryNotice = ({ useEffect, useState }) => (message, loading, retry) => {
    const [held, setHeld] = useState()
    const [elapsed, setElapsed] = useState(false)
    const [failed, setFailed] = useState(false)
    useEffect(() => {
      if (held === undefined) return undefined
      const timer = window.setTimeout(() => { setElapsed(true) }, 400)
      return () => { window.clearTimeout(timer) }
    }, [held])
    if (held !== undefined && !loading && (elapsed || message === undefined)) {
      setHeld(undefined)
      setElapsed(false)
      setFailed(message !== undefined)
    }
    if (failed && (loading || message === undefined)) setFailed(false)
    return {
      message: message ?? held,
      retryBusy: held !== undefined || loading,
      retryFailed: failed,
      onRetry: () => {
        setFailed(false)
        setHeld(message)
        retry()
      },
    }
  }

  const failureNotice = ({ createElement: h, useCallback, useState }, parts, RetryLabel) => (props) => {
    const {
      message, retryLabel: label, retryAriaLabel, retryDisabled, retryBusy, retryFailed, onRetry, children, role = 'alert', className, ...root
    } = props
    styled()
    const [dismissed, setDismissed] = useState(false)
    const dismiss = useCallback(() => { setDismissed(true) }, [])
    if (dismissed && !retryFailed) setDismissed(false)
    const [expanded, setExpanded] = useState(false)
    return h('div', { className: ['dsh-part-notice', className].filter(Boolean).join(' '), ...root },
      retryFailed && !dismissed && h(parts.Toast, { text: message, icon: h(parts.IconWarningOutlineRegular), onDone: dismiss }),
      h('span', { className: 'dsh-part-notice-message', role }, children === undefined ? message
        : h('button', {
          'type': 'button', 'className': 'dsh-part-notice-toggle', 'aria-expanded': expanded, 'onClick': () => { setExpanded(value => !value) },
        }, message, h(parts.IconChevronDownOutlineRegular, { 'size': 12, 'aria-hidden': 'true' }))),
      children !== undefined && h('div', { className: 'dsh-part-notice-details', hidden: !expanded }, children),
      label !== undefined && onRetry !== undefined && h(parts.Button, {
        'variant': 'outline', 'size': 'sm', 'aria-label': retryAriaLabel ?? label, 'aria-busy': retryBusy,
        'disabled': retryDisabled || retryBusy, 'onClick': onRetry,
      }, h(RetryLabel, { busy: retryBusy === true, label })))
  }

  // Props of a menu whose choices come from a server: the last choices stay
  // while a retry runs, and its own row at the foot starts one.
  const retryMenu = ({ createElement: h, useEffect, useId, useState }, RetryLabel) => (items, onSelect, retry) => {
    const id = useId()
    const [held, setHeld] = useState()
    const [elapsed, setElapsed] = useState(false)
    useEffect(() => {
      if (!held) return undefined
      const timer = window.setTimeout(() => { setElapsed(true) }, 800)
      return () => { window.clearTimeout(timer) }
    }, [held])
    if (elapsed && !retry?.loading) {
      setHeld(undefined)
      setElapsed(false)
    }
    const choices = held ?? items
    if (!retry || (!held && !retry.failed && !retry.loading)) return { items, onSelect }
    styled()
    const busy = !!held || retry.loading
    let action = id
    while (choices.some(item => item.id === action)) action += '-'
    const label = h('span', { 'className': 'dsh-part-feedback', 'role': 'status', 'aria-busy': busy, 'aria-label': busy ? retry.loadingLabel : undefined },
      h('span', { className: 'dsh-part-feedback-message' }, held || retry.failed ? retry.message : retry.loadingLabel),
      h('span', { className: 'dsh-part-feedback-action' }, h(RetryLabel, { busy, label: retry.retryLabel })))
    return {
      items: choices,
      footer: [{ id: action, label, disabled: busy }],
      onSelect: (key) => {
        if (key !== action) return onSelect(key)
        if (busy) return undefined
        setHeld(items)
        return retry.onRetry()
      },
    }
  }

  const complete = (exports, require) => {
    const react = require('react')
    const h = react.createElement
    // The page's exports cannot be redefined; their copies can.
    const own = Object.getOwnPropertyDescriptors(exports)
    for (const key of Reflect.ownKeys(own)) own[key].configurable = true
    const all = Object.defineProperties({}, own)
    const add = (name, value) => {
      if (!Object.hasOwn(all, name)) Object.defineProperty(all, name, { value, enumerable: true, configurable: true })
    }
    const symbols = { ...exports.ICON_SYMBOLS }
    for (const { glyph, size, width, height, regular, medium } of icons) {
      const name = glyph.replace(/(?:^|-)(\w)/g, (_, letter) => letter.toUpperCase())
      for (const [weight, title, svg] of [['regular', 'Regular', regular], ['medium', 'Medium', medium]]) {
        const symbol = `dsw-icon-${glyph}-${weight}`
        // The theme draws the sprite from this list, and lets a theme replace what is in it.
        symbols[symbol] ??= svg
        add(`Icon${name}${title}`, iconOf(h, symbol, size, width, height))
      }
    }
    Object.defineProperty(all, 'ICON_SYMBOLS', { value: Object.freeze(symbols), enumerable: true, configurable: true })
    add('InspectButton', inspectButton(h, all.IconInspectOutlineRegular))
    add('DropZone', dropZone(react))
    const RetryLabel = retryLabel(h, all.StateDot)
    add('useRetryNotice', retryNotice(react))
    add('FailureNotice', failureNotice(react, all, RetryLabel))
    add('useRetryMenu', retryMenu(react, RetryLabel))
    // A Browser tab as a reference, which the page's part draws nothing for.
    for (const weight of ['Regular', 'Medium']) {
      const Reference = all[`ReferenceIcon${weight}`]
      const Globe = all[`IconGlobeOutline${weight}`]
      if (Reference === undefined || Globe === undefined) continue
      const value = ({ kind, ...rest }) => kind === 'browser-tab' ? h(Globe, rest) : h(Reference, { kind, ...rest })
      Object.defineProperty(all, `ReferenceIcon${weight}`, { value, enumerable: true, configurable: true })
    }
    return all
  }

  // The client's corners follow superellipse(1.5). WebKit draws no
  // `corner-shape`, and an arc of the same radius looks rounder; one of three
  // quarters of it stays within 0.2px of the curve on average. The client's own
  // rule is changed, so the radii of a theme count as they did.
  const RADII = ['xs', 'sm', 'md', 'lg', 'xl', 'panel'].map((size) => `--dsw-radius-${size}`)
  const fitCorners = () => {
    for (const sheet of document.styleSheets) {
      let rules
      try {
        rules = sheet.cssRules
      } catch {
        // Another origin's sheet cannot be read.
        continue
      }
      for (const { selectorText, style } of rules) {
        if (selectorText !== ':root') continue
        const radii = RADII.map((name) => Number.parseFloat(style.getPropertyValue(name)))
        if (radii.some(Number.isNaN)) continue
        RADII.forEach((name, ix) => style.setProperty(name, `${radii[ix] * 0.75}px`))
        return true
      }
    }
    return false
  }
  if (window.CSS?.supports('corner-shape', 'superellipse(1.5)') === false && !fitCorners()) {
    const isStyle = (node) => node.nodeName === 'STYLE'
    new MutationObserver((records, observer) => {
      const styled = records.some(({ target, addedNodes }) => isStyle(target) || [...addedNodes].some(isStyle))
      if (styled && fitCorners()) observer.disconnect()
    }).observe(document, { childList: true, subtree: true })
  }

  window.__dshPageParts = {
    id: PRIMITIVES,
    complete: (exports, require) => {
      try {
        return complete(exports, require)
      } catch (error) {
        // Every package takes parts from here: without the new ones only their own rows fail.
        window.webkit?.messageHandlers?.dshBridge?.postMessage(JSON.stringify({
          kind: 'slotError', key: 'page parts', message: String(error), abdicated: false,
        }))
        return exports
      }
    },
  }
}
