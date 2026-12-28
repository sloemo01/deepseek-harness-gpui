// Runs in the plugin page before its own scripts. Plugins find the code blocks
// of a reply in the page and put their own content in the place of some. The
// window draws the chat, so the page gets the code blocks of the replies near
// the visible area, in the Web client's markup, and reports what became of them.
//
// A row per reply holds all its code blocks in order: a plugin names a block by
// its row and its place there. Each block sits over the one the window draws and
// is invisible itself; only what a plugin added is seen.
//
// A tool call whose view a plugin draws (`plugin_tool_views.js`) has a row of
// its own, with that view as the one block and nothing to replace in it.
() => {
  /** How long a block may stay replaced by nothing before that is the answer. */
  const EMPTY_AFTER = 400
  const SEAT = { class: 'dsh-plugin-shared-surface', 'data-plugin-hit': 'seat' }
  const KEYS = ['data-chat-anchor-key', 'data-chat-flow-key', 'data-chat-node-key']
  const rows = new Map()
  let due = false

  const element = (name, style, attributes = {}) => {
    const made = document.createElement(name)
    made.style.cssText = style
    for (const [key, value] of Object.entries(attributes)) made.setAttribute(key, value)
    return made
  }

  const set = (style, values) => {
    for (const [key, value] of Object.entries(values)) if (style[key] !== value) style[key] = value
  }

  /** Where a turn of the wheel belongs to the plugin's own scroll area. */
  const areas = (flow, origin) => {
    const found = []
    for (const inner of flow.querySelectorAll('*')) {
      const down = inner.scrollHeight > inner.clientHeight + 1 && inner.clientHeight > 0
      const across = inner.scrollWidth > inner.clientWidth + 1 && inner.clientWidth > 0
      if (!down && !across) continue
      const style = getComputedStyle(inner)
      const scrolls = (overflow) => overflow === 'auto' || overflow === 'scroll'
      const y = down && (scrolls(style.overflowY) || inner.nodeName === 'TEXTAREA')
      const x = across && scrolls(style.overflowX)
      if (!x && !y) continue
      const rect = inner.getBoundingClientRect()
      found.push([rect.x - origin.x, rect.y - origin.y, rect.width, rect.height, x, y])
      if (found.length === 32) break
    }
    return found
  }

  const look = (block) => {
    const { flow, stock } = block
    const whole = flow.getBoundingClientRect()
    if (block.tool) {
      if (!block.ready) return undefined
      // Also where the view failed and nothing took its place: the Web client leaves a gap there.
      if (flow.querySelector('[data-dsh-no-view], [data-slot-error="tool.call.toolview"]') !== null) return { replaced: false, above: 0, below: 0, areas: [] }
    } else if (stock.isConnected && getComputedStyle(stock).display !== 'none') {
      block.emptySince = undefined
      const own = stock.getBoundingClientRect()
      const above = own.top - whole.top
      const below = whole.bottom - own.bottom
      return { replaced: false, above, below, areas: above + below > 0 ? areas(flow, whole) : [] }
    }
    if (whole.height < 1) {
      block.emptySince ??= Date.now()
      if (Date.now() - block.emptySince < EMPTY_AFTER) {
        setTimeout(schedule, EMPTY_AFTER)
        return undefined
      }
    } else block.emptySince = undefined
    return { replaced: true, above: whole.height, below: 0, areas: areas(flow, whole) }
  }

  /**
   * The page's bridge claims the pointer for all of an element, also for the
   * part that is scrolled out of the chat. It passes over a row marked as a
   * seat, whose visible part the window knows. Content that is fixed to the
   * page does not stay in the row and is still claimed.
   */
  const leaveToWindow = (row) => {
    let loose = false
    for (const { flow } of row.blocks.values()) {
      for (const inner of flow.querySelectorAll('*')) {
        if (inner.offsetParent !== null) continue
        const { position, visibility } = getComputedStyle(inner)
        loose ||= position === 'fixed' && visibility === 'visible'
      }
    }
    row.outer.classList.toggle('dsh-plugin-shared-surface', !loose)
  }

  const report = () => {
    due = false
    const looks = []
    for (const [key, row] of rows) {
      leaveToWindow(row)
      for (const [start, block] of row.blocks) {
        if (block.width === 0) continue
        const seen = look(block)
        if (seen === undefined) continue
        const text = JSON.stringify(seen)
        if (text === block.seen) continue
        block.seen = text
        looks.push({ key, start, ...seen })
      }
    }
    if (looks.length > 0) {
      window.webkit?.messageHandlers?.dshBridge?.postMessage(JSON.stringify({ kind: 'codeBlocks', looks }))
    }
  }
  const schedule = () => {
    if (due) return
    due = true
    setTimeout(report, 16)
  }
  const sizes = new ResizeObserver(schedule)
  const changes = new MutationObserver(schedule)

  const makeSeat = () => {
    const seat = element('div', 'position:fixed;overflow:hidden;visibility:hidden;left:0;top:0;width:0;height:0')
    const flow = element('div', 'position:absolute;display:flow-root;font:var(--dsw-font-markdown-base);'
      + 'color:var(--dsw-alias-label-primary);overflow-wrap:anywhere')
    seat.append(flow)
    sizes.observe(flow)
    changes.observe(flow, { childList: true, subtree: true, attributes: true, attributeFilter: ['style', 'class', 'hidden'] })
    return { seat, flow, width: 0, seen: undefined, emptySince: undefined }
  }

  const makeBlock = () => {
    const block = makeSeat()
    // The Web client's block; the window draws the one that is seen.
    const stock = element('div', 'visibility:hidden;overflow:hidden;margin:0', { class: 'md-code-block' })
    const banner = element('div', '', { 'data-code-block-banner': '' })
    const label = element('div', '', { 'data-text-interaction-exclude': '' })
    const content = element('div', '', { 'data-code-block-content': '' })
    const pre = element('pre', '')
    const code = element('code', '')
    code.append('')
    pre.append(code)
    content.append(pre)
    banner.append(label)
    stock.append(banner, content)
    block.flow.append(stock)
    return Object.assign(block, { stock, label, code })
  }

  const makeRow = (key) => {
    const outer = element('div', 'display:contents', { 'data-chat-flow-kind': 'assistant-step', ...SEAT })
    for (const name of KEYS) outer.setAttribute(name, key)
    const reply = element('div', 'display:contents')
    outer.append(reply)
    document.body.append(outer)
    return { outer, reply, blocks: new Map() }
  }

  const write = ([key, streaming, blocks]) => {
    let row = rows.get(key)
    if (row === undefined) rows.set(key, row = makeRow(key))
    // Before the text, so that no plugin takes unfinished text for settled.
    if (streaming) row.reply.setAttribute('data-streaming', 'true')
    const kept = new Set(blocks.map(([start]) => start))
    for (const [start, block] of row.blocks) {
      if (kept.has(start)) continue
      sizes.unobserve(block.flow)
      block.seat.remove()
      row.blocks.delete(start)
    }
    for (const [start, language, text] of blocks) {
      let block = row.blocks.get(start)
      if (block === undefined) row.blocks.set(start, block = makeBlock())
      if (block.label.textContent !== language) block.label.textContent = language
      if (block.code.textContent !== text) {
        // A plugin may watch the text node itself.
        if (block.code.firstChild?.nodeType === Node.TEXT_NODE) block.code.firstChild.data = text
        else block.code.textContent = text
      }
      if (block.seat.parentNode !== row.reply) row.reply.append(block.seat)
    }
    if (!streaming) row.reply.removeAttribute('data-streaming')
  }

  const writeTool = ([key, data]) => {
    let row = rows.get(key)
    if (row === undefined) {
      const outer = element('div', 'display:contents', SEAT)
      const block = Object.assign(makeSeat(), { tool: true, ready: false })
      // A view that is not on screen yet lays out in a likely width.
      block.flow.style.width = '720px'
      outer.append(block.seat)
      document.body.append(outer)
      rows.set(key, row = { outer, blocks: new Map([[0, block]]) })
    }
    const block = row.blocks.get(0)
    row.outer.setAttribute('data-chat-anchor-key', `call:${data.callId}`)
    row.outer.setAttribute('data-chat-call-id', data.callId)
    window.__dshToolViews?.show(key, block.flow, data, () => {
      block.ready = true
      schedule()
    })
  }

  /** The outline of what the window draws over a block. */
  const hole = (x, y, width, height, r) => {
    const turn = (dx, dy) => r === 0 ? '' : `a${r} ${r} 0 0 1 ${dx} ${dy}`
    return `M${x + r} ${y}h${width - 2 * r}${turn(r, r)}v${height - 2 * r}${turn(-r, r)}`
      + `h${2 * r - width}${turn(-r, -r)}v${2 * r - height}${turn(r, -r)}Z`
  }

  const place = (seats) => {
    const shown = new Set()
    for (const [key, start, [x, y, width, height], [left, top, across, down], holes] of seats) {
      const block = rows.get(key)?.blocks.get(start)
      if (block === undefined) continue
      block.width = width
      set(block.flow.style, { left: `${x - left}px`, top: `${y - top}px`, width: `${width}px` })
      if (block.stock !== undefined) set(block.stock.style, { height: `${height}px` })
      if (across <= 0 || down <= 0) continue
      shown.add(block)
      const cut = holes.map(([[a, b, c, d], r]) => hole(a - left, b - top, c, d, r)).join('')
      set(block.seat.style, {
        left: `${left}px`,
        top: `${top}px`,
        width: `${across}px`,
        height: `${down}px`,
        clipPath: cut === '' ? 'none' : `path(evenodd, "M0 0H${across}V${down}H0Z${cut}")`,
        visibility: 'visible',
      })
    }
    for (const row of rows.values()) {
      for (const block of row.blocks.values()) if (!shown.has(block)) set(block.seat.style, { visibility: 'hidden' })
    }
  }

  window.__dshCodeBlocks = {
    update({ renamed, dropped, written, tools, seats }) {
      for (const [was, key] of renamed) {
        const row = rows.get(was)
        if (row === undefined) continue
        rows.delete(was)
        rows.set(key, row)
        for (const name of KEYS) row.outer.setAttribute(name, key)
        for (const block of row.blocks.values()) block.seen = undefined
      }
      for (const key of dropped) {
        const row = rows.get(key)
        if (row === undefined) continue
        for (const block of row.blocks.values()) sizes.unobserve(block.flow)
        window.__dshToolViews?.hide(key)
        row.outer.remove()
        rows.delete(key)
      }
      written.forEach(write)
      tools.forEach(writeTool)
      if (tools.length > 0 || dropped.length > 0) window.__dshToolViews?.changed()
      place(seats)
      schedule()
    },
  }
}
