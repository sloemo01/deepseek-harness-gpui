// Runs in the plugin page before its own scripts.
//
// Focus: in Chromium, for which plugins are written, a clicked button has the
// keyboard afterwards. WebKit gives it only to a control with a `tabindex`, so
// a menu that listens for Escape on its button hears nothing, and one that
// closes on `blur` stays open. Such a control has a `tabindex` while the press
// is under way, which is when WebKit looks for it.
//
// Escape: where the page is a part of the window (`tellsEscape`), an Escape that
// nothing in the page has used is the window's, which closes its dialog. In the
// browser version `plugin_frame.js` does this.
(tellsEscape) => {
  const PRESSED = ['button', 'checkbox', 'color', 'file', 'image', 'radio', 'range', 'reset', 'submit'].map((type) => `[type=${type}]`)
  const PASSED_OVER = `button, summary, a[href], input:is(${PRESSED})`
  const TAKES_IT = 'input, select, textarea, [tabindex], [contenteditable]:not([contenteditable=false])'

  // Safari and the Mac app's web view have it, and no other browser.
  if (typeof GestureEvent === 'function') {
    addEventListener('mousedown', (event) => {
      if (event.button !== 0) return
      const control = event.composedPath().find((node) => node.matches?.(`${PASSED_OVER}, ${TAKES_IT}`))
      if (!control?.matches(PASSED_OVER) || control.hasAttribute('tabindex') || control.matches(':disabled')) return
      control.setAttribute('tabindex', '0')
      setTimeout(() => { control.removeAttribute('tabindex') })
    }, true)
  }

  if (!tellsEscape) return
  addEventListener('keydown', (event) => {
    if (event.key !== 'Escape' || event.defaultPrevented || event.isComposing) return
    if (event.metaKey || event.ctrlKey || event.altKey || event.shiftKey) return
    window.webkit?.messageHandlers?.dshBridge?.postMessage(JSON.stringify({ kind: 'escape', held: event.repeat }))
  })
}
