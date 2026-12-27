// `queryLocalFonts` for the plugins of the page.
//
// WebKit does not tell a page which fonts are installed, so the app lists
// them. As in the original the page needs no permission for it.
() => {
  if (typeof window.queryLocalFonts === 'function') return
  const post = (message) => { window.webkit?.messageHandlers?.dshBridge?.postMessage(JSON.stringify(message)) }
  const waiting = []
  class FontData {
    constructor ([postscriptName, fullName, family, style]) {
      for (const [name, value] of Object.entries({ postscriptName, fullName, family, style })) {
        Object.defineProperty(this, name, { value, enumerable: true })
      }
    }

    // The app does not hand out font files.
    blob () { return Promise.reject(new DOMException('The font file cannot be read.', 'NotAllowedError')) }
  }
  window.FontData ??= FontData
  window.queryLocalFonts = async (options) => {
    const names = options?.postscriptNames
    const wanted = names === undefined ? null : new Set(Array.from(names, String))
    const fonts = await new Promise((resolve) => {
      if (waiting.push(resolve) === 1) post({ kind: 'localFonts' })
    })
    return fonts.filter(([name]) => wanted === null || wanted.has(name)).map((font) => new FontData(font))
  }
  // Every question asked meanwhile gets the same answer.
  window.__dshFonts = (fonts) => { for (const resolve of waiting.splice(0)) resolve(fonts) }
}
