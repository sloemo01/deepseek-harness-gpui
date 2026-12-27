const assert = require('node:assert/strict')
const window = new EventTarget()
const document = { hasFocus: () => false, activeElement: { tagName: 'BODY' } }
new Function('window', 'document', `(${PAGE_ATTENTION})(true)`)(window, document)
const heard = []
for (const name of ['focus', 'blur']) window.addEventListener(name, () => heard.push(name))

// The page itself loses and gets the keyboard while DSH stays in front.
window.dispatchEvent(new Event('blur'))
window.dispatchEvent(new Event('focus'))
assert.deepEqual([heard, document.hasFocus()], [[], true])

// DSH was started behind another app: nothing has changed for a plugin.
window.__dshWindowActive(false)
assert.deepEqual([heard, document.hasFocus()], [[], false])
window.__dshWindowActive(true)
assert.deepEqual([heard.splice(0), document.hasFocus()], [['focus'], true])
window.__dshWindowActive(false)
window.__dshWindowActive(false)
assert.deepEqual([heard.splice(0), document.hasFocus()], [['blur'], false])
window.__dshWindowActive(true)
assert.deepEqual([heard.splice(0), document.hasFocus()], [['focus'], true])

document.activeElement.tagName = 'IFRAME'
window.dispatchEvent(new Event('blur'))
assert.deepEqual(heard, ['blur'])

// In a browser: the keyboard goes from the tab to its frame, then to another tab.
{
  const window = new EventTarget()
  const tab = new EventTarget()
  let front = true
  tab.document = { hasFocus: () => front }
  const document = { activeElement: { tagName: 'BODY' } }
  new Function('window', 'document', 'tab', `(${PAGE_ATTENTION})(true, tab)`)(window, document, tab)
  const heard = []
  for (const name of ['focus', 'blur']) window.addEventListener(name, () => heard.push(name))
  tab.dispatchEvent(new Event('blur'))
  window.dispatchEvent(new Event('focus'))
  setTimeout(() => {
    assert.deepEqual([heard, document.hasFocus()], [[], true])
    front = false
    window.dispatchEvent(new Event('blur'))
    setTimeout(() => {
      assert.deepEqual([heard.splice(0), document.hasFocus()], [['blur'], false])
      front = true
      tab.dispatchEvent(new Event('focus'))
      setTimeout(() => assert.deepEqual([heard, document.hasFocus()], [['focus'], true]), 5)
    }, 5)
  }, 5)
}
