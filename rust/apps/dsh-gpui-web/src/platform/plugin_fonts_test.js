const assert = require('node:assert/strict')
const sent = []
const page = () => ({ webkit: { messageHandlers: { dshBridge: { postMessage: text => sent.push(JSON.parse(text)) } } } })
const start = window => new Function('window', `(${PAGE_FONTS})()`)(window)

;(async () => {
  const window = page()
  start(window)
  // Nothing is asked of the app before a plugin wants the fonts.
  assert.deepEqual(sent, [])
  const all = window.queryLocalFonts()
  const one = window.queryLocalFonts({ postscriptNames: ['Menlo-Bold'] })
  assert.deepEqual(sent.splice(0), [{ kind: 'localFonts' }])
  window.__dshFonts([['Menlo-Regular', 'Menlo Regular', 'Menlo', 'Regular'], ['Menlo-Bold', 'Menlo Bold', 'Menlo', 'Bold']])
  assert.deepEqual((await all).map(font => ({ ...font })), [
    { postscriptName: 'Menlo-Regular', fullName: 'Menlo Regular', family: 'Menlo', style: 'Regular' },
    { postscriptName: 'Menlo-Bold', fullName: 'Menlo Bold', family: 'Menlo', style: 'Bold' },
  ])
  assert.deepEqual((await one).map(font => font.fullName), ['Menlo Bold'])
  await assert.rejects((await one)[0].blob(), { name: 'NotAllowedError' })

  // A later question asks again: fonts come and go.
  const later = window.queryLocalFonts()
  assert.deepEqual(sent.splice(0), [{ kind: 'localFonts' }])
  window.__dshFonts([])
  assert.deepEqual(await later, [])

  // An engine that has it keeps its own.
  const own = () => 'own'
  const chromium = { ...page(), queryLocalFonts: own }
  start(chromium)
  assert.equal(chromium.queryLocalFonts, own)
})().catch(error => { console.error(error); process.exit(1) })
