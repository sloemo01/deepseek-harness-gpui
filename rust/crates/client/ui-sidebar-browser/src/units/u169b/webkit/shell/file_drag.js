// Runs before the page's own scripts, and holds the page's side of the desktop
// shell's file drag: `prepare`, `cancel`, `start` and `release`, as the original
// declares them in `@deepseek-ai/dsh-util-file-drag`.
//
// The original's packages take `window.dshDesktop` as the sign of its whole
// desktop shell and then ask for parts this window does not have. So only the
// file drag package sees it, while that starts.
(() => {
  const channel = window.webkit?.messageHandlers?.dshFileDrag
  if (channel === undefined) return
  const send = message => channel.postMessage(message)

  const encode = (bytes) => {
    if (typeof bytes.toBase64 === 'function') return bytes.toBase64()
    return new Promise((resolve, reject) => {
      const reader = new FileReader()
      reader.onload = () => { resolve(reader.result.slice(reader.result.indexOf(',') + 1)) }
      reader.onerror = () => { reject(reader.error) }
      reader.readAsDataURL(new Blob([bytes]))
    })
  }

  const optional = value => value === undefined || typeof value === 'string'
  const preparing = new Map()

  const prepare = async (source, requestId) => {
    if (typeof requestId !== 'string' || requestId.length === 0 || requestId.length > 128 || preparing.has(requestId)) {
      throw new Error('Invalid file preparation identity')
    }
    if (typeof source?.mediaType !== 'string' || !optional(source.name) || !optional(source.outputExtension)) {
      throw new Error('Invalid file drag request')
    }
    // The page sends the bytes instead.
    if (source.kind === 'resource' && typeof source.address === 'string') return undefined
    if (source.kind !== 'bytes' || !(source.bytes instanceof Uint8Array)) throw new Error('Invalid file drag request')
    const request = { cancelled: false }
    preparing.set(requestId, request)
    const open = () => { if (request.cancelled) throw new Error('File preparation cancelled') }
    try {
      const bytes = await encode(source.bytes)
      open()
      const handle = await send({ verb: 'prepare', bytes, name: source.name ?? '', ending: source.outputExtension ?? '' })
      if (request.cancelled) release(handle)
      open()
      return handle
    } finally {
      preparing.delete(requestId)
    }
  }
  const cancel = (requestId) => {
    const request = preparing.get(requestId)
    if (request !== undefined) request.cancelled = true
  }
  const start = handle => send({ verb: 'start', handle })
  const release = (handle) => { send({ verb: 'release', handle }).catch(() => undefined) }

  const desktop = Object.freeze({ protocolVersion: 1, fileDrag: Object.freeze({ prepare, cancel, start, release }) })
  const takeBack = () => { if (window.dshDesktop === desktop) delete window.dshDesktop }
  window.__dshFileDrag = Object.freeze({
    lend () {
      if ('dshDesktop' in window) return
      window.dshDesktop = desktop
      // Also when the package fails to start.
      queueMicrotask(takeBack)
    },
    takeBack,
  })
})()
