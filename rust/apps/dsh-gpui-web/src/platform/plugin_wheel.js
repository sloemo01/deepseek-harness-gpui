// The window scrolls what a plugin's box stands in: the Plugins page, the chat.
// The wheel goes past the box to the window, as past any other element of the
// Web client, unless something under the pointer scrolls or takes the wheel
// itself. The page says which whenever other content comes under the pointer.
() => {
  const SEAT = '.dsh-plugin-shared-surface'
  /** How long the pointer may move over one element before it is looked at again. */
  const AGAIN = 200
  const listening = new WeakSet()
  const add = EventTarget.prototype.addEventListener
  EventTarget.prototype.addEventListener = function (type, ...rest) {
    if (type === 'wheel' || type === 'mousewheel') listening.add(this ?? window)
    return add.call(this, type, ...rest)
  }

  const takesWheel = (at) => {
    if (at.onwheel != null) return true
    const own = Object.keys(at)
    // React listens for every event on each of its roots, whoever wants it.
    if (listening.has(at) && !own.some((key) => key.startsWith('_reactListening'))) return true
    const props = own.find((key) => key.startsWith('__reactProps$'))
    return props !== undefined && Boolean(at[props]?.onWheel ?? at[props]?.onWheelCapture)
  }
  const scrolls = (overflow) => overflow === 'auto' || overflow === 'scroll'

  /** Whether the plugin keeps a turn of the wheel here, by direction. */
  const kept = (path) => {
    let across = false
    let down = false
    for (const at of path) {
      if (at.nodeType !== 1) continue
      if (at.localName === 'iframe' || takesWheel(at)) return { across: true, down: true }
      const { overflowX, overflowY } = getComputedStyle(at)
      across ||= scrolls(overflowX) && at.scrollWidth > at.clientWidth + 1
      down ||= (scrolls(overflowY) || at.localName === 'textarea') && at.scrollHeight > at.clientHeight + 1
      if (at.matches(SEAT)) return { across, down }
    }
    // Not in a box: something of the plugin's lies over the window here.
    return { across: true, down: true }
  }

  let told
  let looked = -Infinity
  const look = (event) => {
    looked = event.timeStamp
    const { across, down } = kept(event.composedPath())
    const now = `${across} ${down}`
    if (now === told) return
    told = now
    window.webkit?.messageHandlers?.dshBridge?.postMessage(JSON.stringify({ kind: 'wheel', across, down }))
  }
  window.addEventListener('pointerover', look, { capture: true, passive: true })
  window.addEventListener('pointermove', (event) => {
    if (event.timeStamp - looked >= AGAIN) look(event)
  }, { capture: true, passive: true })
}
