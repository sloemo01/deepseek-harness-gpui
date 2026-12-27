// Run by `node -e` with `PAGE_FULL`, the page script, as a string.
const assert = require('node:assert/strict')

// The page in a browser `narrow` or not, or in the Mac app. `mark` is what the
// client's own start does.
function page ({ narrow, desktop = false }) {
  const dataset = {}
  const media = Object.assign(new EventTarget(), { matches: narrow })
  const styles = []
  const observers = []
  const changed = () => { for (const told of observers) told() }
  const root = { dataset, append: (style) => styles.push(style) }
  const start = new Function('window', 'document', 'matchMedia', 'MutationObserver', 'addEventListener', 'setTimeout', `return (${PAGE_FULL})`)
  start({}, { documentElement: root, createElement: () => ({}), createRange: () => ({}) }, () => media, class {
    constructor (told) { observers.push(told) }
    observe () {}
  }, () => {}, () => 1)(desktop)
  return {
    dataset,
    styles,
    mark () { dataset.platform = 'darwin'; changed() },
    resize (to) { media.matches = to; media.dispatchEvent(new Event('change')) },
  }
}

{
  const { dataset, styles, mark, resize } = page({ narrow: true })
  assert.equal(styles.length, 1)
  mark()
  assert.equal('platform' in dataset, false)
  resize(false)
  assert.equal(dataset.platform, 'darwin', 'a phone on its side, wide enough for the Mac layout')
  resize(true)
  assert.equal('platform' in dataset, false)
}
{
  const { dataset, mark, resize } = page({ narrow: false })
  resize(true)
  resize(false)
  assert.equal('platform' in dataset, false, 'the client has not started yet')
  mark()
  assert.equal(dataset.platform, 'darwin')
}
{
  const { dataset, mark, resize } = page({ narrow: true, desktop: true })
  mark()
  resize(true)
  assert.equal(dataset.platform, 'darwin', 'the Mac window has its buttons at any width')
}
