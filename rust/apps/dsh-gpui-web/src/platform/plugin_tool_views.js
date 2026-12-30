// Runs in the plugin page before its own scripts. A plugin can give its tools
// their own view in the chat (slot `tool.call.toolview`, keyed by tool name).
// The window draws the chat, so `plugin_code_blocks.js` places one element per
// call of such a tool, and the views are rendered into those elements here,
// through the Web client's own slot: its order, its error handling.
// The same entry draws other places the window has no mapping for: a surface
// named `place:<slot>?<owner props>` takes the plugins' entries of that slot,
// or with `only` among the props the one of that id.
(shown, stock) => {
  const SLOT = 'tool.call.toolview'
  // With `gap`, entries stand in a row and the window takes their width. An
  // `icon` stands centered beside its label. With `declare`, nobody else in
  // this page declares the place.
  const PLACES = {
    'conversation.session.header.actions': { scope: 'session', gap: 10 },
    'conversation.composer.dock': { scope: 'session', gap: 12 },
    'conversation.chat.assistant-actions': { scope: 'session', gap: 8 },
    'settings.general.item': { scope: 'root' },
    'settings.general.group.notifications.item': { scope: 'root', declare: true },
    'settings.section.icon': { scope: 'root', icon: true },
    'sidebar.workspaces.header.action': { scope: 'root', gap: 4, declare: true },
  }
  // Nobody declares this place either; the page's bridge draws it.
  const DECLARED = { 'conversation.session.panel.section': { kind: 'list', scope: 'session' } }
  const SECTION = 'settings.section'
  const ICON = 'settings.section.icon'
  // Buttons beside "Add workspace" in the window's sidebar. They look like the
  // header's own.
  const HEADER = 'sidebar.workspaces.header.action'
  const BUTTON = `.dsh-plugin-shared-surface[data-plugin-shared-surface="place:${HEADER}"] button`
  const HEADER_STYLE = `
    ${BUTTON} { flex: none; display: inline-flex; align-items: center; justify-content: center; width: 28px; height: 28px; margin: 0; padding: 0; border: 0; border-radius: var(--dsw-radius-sm); background: transparent; color: var(--dsw-alias-label-secondary); cursor: pointer }
    ${BUTTON}:hover:not(:disabled) { background: var(--dsw-alias-interactive-bg-hover) }
    ${BUTTON}:focus-visible { outline: var(--dsw-focus-ring-width) solid var(--dsw-focus-ring-color, var(--dsw-alias-state-business-primary)); outline-offset: -2px }
    ${BUTTON}:disabled { opacity: 0.4; cursor: default }
  `
  const PLACE = 'place:'
  // The window's seat of a plugin's icon in the left sidebar.
  const LAUNCHER = 'sidebar-panel-icon:'
  const bundled = new Set(stock)
  const places = new Map()
  const cards = new Map()
  let placed
  let seats = 0
  const calls = new Map()
  const listeners = new Set()
  let version = 0
  let sessions
  let reference
  let names = new Set()
  let told

  const post = (message) => window.webkit?.messageHandlers?.dshBridge?.postMessage(JSON.stringify(message))
  const changed = () => {
    version += 1
    for (const listener of listeners) listener()
  }

  // One folder at a time: the window answers through `added`.
  let adding
  const addWorkspace = (path) => {
    if (adding !== undefined) return Promise.resolve(false)
    return new Promise((resolve) => {
      adding = resolve
      post({ kind: 'addWorkspace', path: String(path) })
      changed()
    })
  }
  const headerOwner = () => ({ busy: adding !== undefined, addWorkspace })

  /** Text of a JSON string's inside, without an escape that is still coming in. */
  const decoded = (raw) => {
    for (let cut = 0; cut <= 6 && cut <= raw.length; cut++) {
      try {
        return JSON.parse(`"${raw.slice(0, raw.length - cut)}"`)
      } catch { /* a shorter part */ }
    }
    return ''
  }

  /** The top-level fields of an object whose text may still come in. */
  const scan = (text) => {
    const fields = new Map()
    let at = 0
    const space = () => { while (at < text.length && ' \n\r\t'.includes(text[at])) at++ }
    const string = () => {
      const from = ++at
      while (at < text.length && text[at] !== '"') at += text[at] === '\\' ? 2 : 1
      const done = at < text.length
      const raw = text.slice(from, at)
      at++
      return { raw, done }
    }
    space()
    if (text[at++] !== '{') return { fields, closed: false }
    for (;;) {
      space()
      if (text[at] === ',') { at++; continue }
      if (text[at] !== '"') return { fields, closed: text[at] === '}' }
      const key = string()
      space()
      if (!key.done || text[at++] !== ':') return { fields, closed: false }
      space()
      if (at >= text.length) return { fields, closed: false }
      if (text[at] === '"') {
        const { raw, done } = string()
        fields.set(decoded(key.raw), { text: decoded(raw), done })
        continue
      }
      const from = at
      let depth = 0
      while (at < text.length) {
        const c = text[at]
        if (c === '"') { string(); continue }
        if (c === '[' || c === '{') depth++
        else if (depth === 0 && (c === ',' || c === '}')) break
        else if (c === ']' || c === '}') depth--
        at++
      }
      const done = at < text.length
      let value
      if (done) try { value = JSON.parse(text.slice(from, at)) } catch { /* left out */ }
      fields.set(decoded(key.raw), { value, done })
    }
  }

  /** The Web client's reader of a call's arguments (`PartialArguments`). */
  const argumentsOf = (text, sealed) => {
    let read
    const all = () => read ??= scan(text)
    const field = (key) => all().fields.get(key)
    const textOf = (key) => field(key)?.text
    return {
      get isSealed() { return sealed },
      get invalid() { return sealed && text !== '' && !all().closed },
      closed: () => sealed || all().closed,
      keys: () => [...all().fields.keys()],
      has: key => field(key) !== undefined,
      complete: key => field(key)?.done === true,
      text: textOf,
      textPrefix: (key, most) => textOf(key)?.slice(0, Math.max(1, Math.floor(most))),
      stringLength: key => textOf(key)?.length,
      stringExceeds: (key, most) => (textOf(key)?.length ?? 0) > Math.max(0, Math.floor(most)),
      value: key => field(key)?.value,
    }
  }

  const build = (React, ReactDOM, loadImage, slots) => {
    const h = React.createElement
    const useDisclosure = () => {
      const [expanded, setExpanded] = React.useState(false)
      const toggle = React.useCallback(() => { setExpanded(open => !open) }, [])
      return { expanded, setExpanded, toggle }
    }
    const openFile = (path, options) => { post({ kind: 'openFile', path: String(path), line: options?.line ?? null }) }
    // The window's own row stays where no view is.
    const none = h('span', { 'data-dsh-no-view': '', hidden: true })
    const Call = React.memo(({ call, renderSlot }) => {
      const { data, ready } = call
      const owner = React.useMemo(() => ({
        callId: data.callId, toolName: data.toolName, phase: data.phase, block: data.block,
        cwd: data.cwd ?? undefined, home: data.home ?? undefined, openFile, loadImage, useDisclosure, inspect: undefined,
      }), [data])
      React.useLayoutEffect(ready)
      return data.denied ? none : renderSlot(SLOT, owner, { entryKey: data.toolName, fallback: none })
    })
    /** Every plugin's entry of a place; the window draws the client's own. */
    const Place = React.memo(({ slot, only, owner, renderSlot }) => {
      const ids = new Set()
      for (const entry of slots.entries(slot)) {
        if (ofPlugin(entry) && (only === undefined || entry.options.id === only)) ids.add(entry.options.id)
      }
      const { gap, icon } = PLACES[slot]
      return h('div', { style: icon ? { display: 'flex', fontSize: 14, lineHeight: '22px' } : gap === undefined ? undefined : { display: 'flex', alignItems: 'center', gap, width: 'max-content', height: '100%', whiteSpace: 'nowrap' } },
        [...ids].map(id => h(React.Fragment, { key: id }, renderSlot(slot, owner, { only: id }))))
    })
    /** An icon that cannot be drawn leaves the others alone. */
    class Alone extends React.Component {
      state = { failed: false }
      static getDerivedStateFromError() { return { failed: true } }
      render() { return this.state.failed ? null : this.props.children }
    }
    return ({ renderSlot, SessionProvider }) => {
      React.useSyncExternalStore((listener) => {
        listeners.add(listener)
        return () => { listeners.delete(listener) }
      }, () => version)
      const icons = [...cards].map(([element, { Icon, size, key }]) => ReactDOM.createPortal(h(Alone, null, h(Icon, { size })), element, key))
      const at = scope => [...places].filter(([, { slot }]) => PLACES[slot].scope === scope).map(([element, { slot, only, owner, key }]) =>
        ReactDOM.createPortal(h(Place, { slot, only, owner: slot === HEADER ? headerOwner() : owner, renderSlot, version }), element, key))
      if (reference === undefined) return [...icons, ...at('root')]
      const views = [...calls].map(([key, call]) => ReactDOM.createPortal(h(Call, { call, renderSlot }), call.element, key))
      return [...icons, ...at('root'), h(SessionProvider, { key: 'session', session: reference.value, children: [...views, ...at('session')] })]
    }
  }

  const follow = (again) => {
    if (sessions === undefined) return
    reference?.value.release()
    reference = undefined
    const id = shown
    if (id !== undefined) {
      try {
        reference = { value: sessions.retain(id, { source: 'mainView', facets: { conversation: true } }) }
      } catch {
        // A Session created a moment ago is not in the page's list yet.
        if (again) sessions.refresh().then(() => { if (shown === id) follow(false) }, () => undefined)
      }
    }
    changed()
  }

  const ofPlugin = ({ module, registrant }) => {
    const name = module ?? registrant
    return name !== undefined && !name.startsWith('@deepseek-ai/') && registrant !== 'gpui-plugin-bridge'
  }

  const tell = (slots, final) => {
    const winners = new Map()
    for (const entry of slots.entries(SLOT)) {
      const { key, priority = 0 } = entry.options
      // Here the bundled views are absent; with them, a plugin's would need a lower priority.
      if (winners.has(key) || (bundled.has(key) && priority >= 0)) continue
      winners.set(key, ofPlugin(entry))
    }
    names = new Set([...winners].filter(([, plugin]) => plugin).map(([key]) => key))
    const text = JSON.stringify([...names].sort())
    if (text === told || (names.size === 0 && !final)) return
    told = text
    post({ kind: 'toolViews', names: [...names] })
  }

  const tellPlaces = (slots, final) => {
    const found = Object.keys(PLACES).filter(slot => slots.entries(slot).some(ofPlugin))
    // Where plugins put their settings pages, and which of those have an icon.
    const sections = {}
    for (const entry of slots.entries(SECTION)) if (ofPlugin(entry)) sections[entry.options.id] = entry.options.order ?? 0
    const icons = slots.entries(ICON).filter(ofPlugin).map(({ options }) => options.id)
    pose(icons)
    const text = JSON.stringify([found, sections, icons])
    if (text === placed || (found.length === 0 && Object.keys(sections).length === 0 && !final)) return
    placed = text
    post({ kind: 'places', slots: found, sections, icons })
  }

  // An open settings page takes the whole page of the plugins, so for that time
  // the window shows pictures of the icons beside it, taken in seats out of sight.
  // It has only pictures of the icons on the cards of the sidebar's Start page.
  const posing = new Map()
  const launchers = new Map()
  const INK = [
    'color', 'display', 'visibility', 'opacity', 'transform', 'transform-origin', 'fill', 'fill-opacity', 'fill-rule', 'clip-rule', 'stroke',
    'stroke-opacity', 'stroke-width', 'stroke-linecap', 'stroke-linejoin', 'stroke-miterlimit', 'stroke-dasharray', 'stroke-dashoffset', 'stop-color', 'stop-opacity',
  ]
  const sourceOf = (drawn, width, height) => {
    if (drawn.localName === 'img') return drawn.currentSrc
    const copy = drawn.cloneNode(true)
    const copies = [copy, ...copy.querySelectorAll('*')]
    for (const [index, element] of [drawn, ...drawn.querySelectorAll('*')].entries()) {
      const look = getComputedStyle(element)
      for (const name of INK) copies[index].style.setProperty(name, look.getPropertyValue(name))
    }
    copy.setAttribute('xmlns', 'http://www.w3.org/2000/svg')
    copy.setAttribute('width', width)
    copy.setAttribute('height', height)
    return `data:image/svg+xml,${encodeURIComponent(new XMLSerializer().serializeToString(copy))}`
  }
  /** The colored tile of the plugin's own that an icon stands on, if any. */
  const tileOf = (drawn, element) => {
    for (let at = drawn.parentElement; at && at !== element; at = at.parentElement) {
      const { backgroundColor: color, borderTopLeftRadius: corner } = getComputedStyle(at)
      if (color !== 'transparent' && !/[,/] ?0\)$/.test(color)) return { box: at.getBoundingClientRect(), color, radius: parseFloat(corner) || 0 }
    }
  }
  const takePicture = async (element, seat) => {
    const drawn = element.querySelector('svg, img')
    const icon = drawn?.getBoundingClientRect() ?? { width: 0, height: 0 }
    if (icon.width < 1 || icon.height < 1) return
    const tile = tileOf(drawn, element)
    const { width, height } = tile?.box ?? icon
    const source = sourceOf(drawn, icon.width, icon.height)
    const look = [source, tile?.color, tile?.radius, width, height].join(' ')
    if (look === seat.look) return
    seat.look = look
    try {
      const image = new Image()
      image.src = source
      await image.decode()
      const canvas = document.createElement('canvas')
      canvas.width = Math.ceil(width * 3)
      canvas.height = Math.ceil(height * 3)
      const ink = canvas.getContext('2d')
      ink.scale(canvas.width / width, canvas.height / height)
      if (tile) {
        ink.fillStyle = tile.color
        ink.beginPath()
        ink.roundRect(0, 0, width, height, tile.radius)
        ink.fill()
      }
      ink.drawImage(image, tile ? icon.left - tile.box.left : 0, tile ? icon.top - tile.box.top : 0, icon.width, icon.height)
      const png = canvas.toDataURL('image/png').split(',')[1]
      if (seat.look === look) post({ kind: 'sectionIcon', id: seat.only, active: seat.active, width, height, png })
    } catch { /* not loaded, or from another site: the window keeps its own icon */ }
  }
  const outOfSight = () => {
    const element = document.createElement('div')
    element.style.cssText = 'position:fixed;left:-200px;top:0;pointer-events:none'
    element.setAttribute('aria-hidden', 'true')
    document.body.append(element)
    contents.observe(element, WATCHED)
    return element
  }
  const poseCards = (entries) => {
    const wanted = new Map(entries.map(entry => [entry.id, entry]))
    for (const [element, { id, Icon, size }] of cards) {
      const entry = wanted.get(id)
      if (entry?.Icon === Icon && entry.size === size) {
        wanted.delete(id)
        continue
      }
      element.remove()
      posing.delete(element)
      cards.delete(element)
    }
    for (const { id, Icon, size } of wanted.values()) {
      const element = outOfSight()
      // The ink of the original's cards.
      element.style.color = 'var(--dsw-alias-label-secondary)'
      cards.set(element, { id, Icon, size, key: `card:${seats++}` })
      posing.set(element, { only: `card:${id}`, active: false })
    }
    changed()
  }
  const pose = (ids) => {
    for (const [element, { only }] of posing) {
      if (cards.has(element) || ids.includes(only)) continue
      element.remove()
      posing.delete(element)
    }
    const seated = new Set([...posing.values()].map(({ only }) => only))
    for (const only of ids.filter(id => !seated.has(id))) {
      for (const active of [false, true]) {
        const element = outOfSight()
        posing.set(element, { only, active })
        // The size the window's navigation draws them at.
        places.set(element, { slot: ICON, only, key: `place:${seats++}`, owner: { size: 16, active } })
      }
    }
  }

  // The window reads a surface's size only when it draws, so it is told of changes.
  const sizes = new Map()
  let measuring = false
  const measure = () => {
    if (measuring) return
    measuring = true
    requestAnimationFrame(() => {
      measuring = false
      let resized = false
      for (const [element, before] of sizes) {
        const range = document.createRange()
        range.selectNodeContents(element)
        const { width, height } = range.getBoundingClientRect()
        const now = `${Math.round(width)}x${Math.round(height)}`
        if (now === before) continue
        sizes.set(element, now)
        resized = true
      }
      if (resized) post({ kind: 'resized' })
      for (const [element, seat] of [...posing, ...launchers]) void takePicture(element, seat)
    })
  }
  const contents = new MutationObserver(measure)
  const WATCHED = { childList: true, subtree: true, characterData: true, attributes: true, attributeFilter: ['class', 'style', 'hidden'] }

  /** The window opens and closes its surfaces as children of the page's body. */
  const findPlaces = () => {
    let moved = false
    for (const element of sizes.keys()) {
      if (element.isConnected) continue
      sizes.delete(element)
      launchers.delete(element)
    }
    for (const element of document.body.querySelectorAll(':scope > [data-plugin-shared-surface]')) {
      if (sizes.has(element)) continue
      sizes.set(element, '')
      const name = element.getAttribute('data-plugin-shared-surface')
      if (name.startsWith(LAUNCHER)) launchers.set(element, { only: `panel:${name.slice(LAUNCHER.length)}`, active: false })
      contents.observe(element, WATCHED)
    }
    for (const element of places.keys()) {
      if (element.isConnected) continue
      places.delete(element)
      moved = true
    }
    for (const element of document.body.querySelectorAll(`:scope > [data-plugin-shared-surface^="${PLACE}"]`)) {
      if (places.has(element)) continue
      const [slot, ...owner] = element.getAttribute('data-plugin-shared-surface').slice(PLACE.length).split('?')
      if (PLACES[slot] === undefined) continue
      // The window's own, empty content is the surface's first child.
      if (PLACES[slot].gap !== undefined || PLACES[slot].icon) element.style.display = 'flex'
      if (PLACES[slot].icon) element.style.alignItems = 'center'
      const { only, ...props } = owner.length === 0 ? {} : JSON.parse(owner.join('?'))
      places.set(element, { slot, only, key: `place:${seats++}`, owner: props })
      moved = true
    }
    if (moved) changed()
  }

  window.__dshToolViews = {
    adopt(ctx, require) {
      const React = require('react')
      const ReactDOM = require('react-dom')
      const style = document.createElement('style')
      style.textContent = HEADER_STYLE
      document.head?.append(style)
      ctx.inject(['slots', 'sessions'], (ready) => {
        const slots = ready.get('slots')
        sessions = ready.get('sessions')
        const images = () => ctx.get('uiConversation')
        const loadImage = Object.assign(image => images().imageUrl(shown, image), {
          peek: image => images()?.peekImageUrl?.(shown, image),
        })
        const children = { 'gpui.tool-views.session': { kind: 'list', scope: 'session' }, ...DECLARED }
        const own = Object.entries(PLACES).filter(([, { declare }]) => declare)
        const others = Object.entries(PLACES).filter(([, { declare }]) => !declare)
        for (const [slot, { scope }] of own) children[slot] = { kind: 'list', scope }
        slots.inject('gpui.bridge.outlet', () => {
          const dispose = slots.register({
            name: 'gpui.bridge.outlet', id: 'gpui.tool-views', registrant: 'gpui-plugin-bridge', children,
          }, build(React, ReactDOM, loadImage, slots))
          // Declared by their own packages; this entry only renders them.
          children[SLOT] = { kind: 'keyed', scope: 'session' }
          for (const [slot, { scope }] of others) children[slot] = { kind: 'list', scope }
          return () => {
            for (const slot of [SLOT, ...others.map(([slot]) => slot)]) delete children[slot]
            dispose()
          }
        })
        ready.on('slots/changed', (key) => {
          if (key === SLOT) tell(slots, told !== undefined)
          if (PLACES[key] === undefined && key !== SECTION) return
          tellPlaces(slots, placed !== undefined)
          if (places.size > 0) changed()
        })
        tell(slots, false)
        tellPlaces(slots, false)
        const last = setTimeout(() => { tell(slots, true); tellPlaces(slots, true) }, 4000)
        const bodies = new MutationObserver(findPlaces)
        bodies.observe(document.body, { childList: true })
        // A change of theme repaints the icons without changing them.
        contents.observe(document.documentElement, { attributes: true })
        // Pictures and transitions change sizes without changing the tree.
        for (const event of ['load', 'transitionend']) document.addEventListener(event, measure, true)
        findPlaces()
        follow(true)
        return () => {
          clearTimeout(last)
          bodies.disconnect()
          contents.disconnect()
          for (const event of ['load', 'transitionend']) document.removeEventListener(event, measure, true)
        }
      })
    },
    follow(id) {
      if (shown === id) return
      shown = id
      follow(true)
    },
    show(key, element, data, ready) {
      const { args, sealed } = data
      data.block.args = argumentsOf(args, sealed)
      calls.set(key, { element, data, ready })
    },
    hide: key => calls.delete(key),
    headerOwner,
    /** Whether the folder a button asked for is a workspace now. */
    added(ok) {
      const resolve = adding
      adding = undefined
      resolve?.(ok === true)
      changed()
    },
    /** The icons of the Start page's cards: `{ id, Icon, size }`. */
    cards: poseCards,
    changed,
  }
}
