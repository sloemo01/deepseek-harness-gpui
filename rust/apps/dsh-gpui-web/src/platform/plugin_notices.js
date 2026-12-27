// `Notification` for the plugins of the page.
//
// WebKit has none for a page inside an app, so the app shows them. As in the
// original the page always counts as allowed; macOS itself asks the person
// before the first one, and an 'error' event tells what it does not show.
() => {
  const post = (message) => { window.webkit?.messageHandlers?.dshBridge?.postMessage(JSON.stringify(message)) }
  const EVENTS = ['show', 'click', 'close', 'error']
  // Kept here for as long as macOS may report on them.
  const open = new Map()
  let last = 0
  let used = false
  const allowed = () => {
    if (!used) post({ kind: 'noticesUsed' })
    used = true
    return 'granted'
  }
  class Notification extends EventTarget {
    #id = ++last
    #handlers = new Map()

    static get permission () { return allowed() }
    static get maxActions () { return 0 }
    static requestPermission (done) {
      done?.(allowed())
      return Promise.resolve('granted')
    }

    constructor (title, options) {
      if (arguments.length === 0) throw new TypeError("Failed to construct 'Notification': 1 argument required, but only 0 present.")
      super()
      const { body = '', tag = '', silent = null, data = null, icon = '', dir = 'auto', lang = '', requireInteraction = false } = options ?? {}
      const facts = { title: String(title), body: String(body), tag: String(tag), silent, data, icon: String(icon), dir, lang, requireInteraction, timestamp: Date.now() }
      for (const [name, value] of Object.entries(facts)) Object.defineProperty(this, name, { value, enumerable: true })
      for (const name of EVENTS) {
        Object.defineProperty(this, `on${name}`, {
          get: () => this.#handlers.get(name) ?? null,
          set: (handler) => {
            this.removeEventListener(name, this.#handlers.get(name))
            if (typeof handler !== 'function') { this.#handlers.delete(name); return }
            this.#handlers.set(name, handler)
            this.addEventListener(name, handler)
          },
        })
      }
      allowed()
      open.set(this.#id, this)
      post({ kind: 'notice', id: this.#id, title: facts.title, body: facts.body, tag: facts.tag, silent: silent === true })
    }

    close () {
      if (!open.delete(this.#id)) return
      post({ kind: 'noticeClosed', id: this.#id })
      setTimeout(() => { this.dispatchEvent(new Event('close')) })
    }
  }
  Object.defineProperty(window, 'Notification', { value: Notification, configurable: true, writable: true })
  window.__dshNotice = (id, what) => {
    const notice = open.get(id)
    if (what === 'close' || what === 'error') open.delete(id)
    notice?.dispatchEvent(new Event(what))
  }
}
