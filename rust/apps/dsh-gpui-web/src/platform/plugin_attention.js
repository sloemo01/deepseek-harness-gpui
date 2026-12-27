// Whether DSH is in front, for the plugins of the page beside the window.
//
// This page has the keyboard only while a field of its own does. A plugin asks
// `document.hasFocus()`, and waits for `focus` and `blur` of `window`, to know
// whether the person looks at DSH: it hears that from the window instead. In a
// browser the page is a frame, and `tab` is the window around it.
(active, tab) => {
  let telling = false
  // The first word of the window only corrects the guess the page began with.
  let told = tab !== undefined
  const hear = (now) => {
    const silent = !told
    told = true
    if (now === active) return
    active = now
    if (silent) return
    telling = true
    try { window.dispatchEvent(new Event(now ? 'focus' : 'blur')) } finally { telling = false }
  }
  // The keyboard moves between the tab and its frame: only the end counts.
  const look = () => { if (tab) setTimeout(() => hear(tab.document.hasFocus())) }
  document.hasFocus = () => active
  for (const name of ['focus', 'blur']) {
    tab?.addEventListener(name, look)
    window.addEventListener(name, (event) => {
      if (event.target !== window || telling) return
      look()
      // A frame of the page that takes the keyboard: plugins see that so too.
      if (name === 'blur' && document.activeElement?.tagName === 'IFRAME') return
      event.stopImmediatePropagation()
    }, true)
  }
  window.__dshWindowActive = hear
}
