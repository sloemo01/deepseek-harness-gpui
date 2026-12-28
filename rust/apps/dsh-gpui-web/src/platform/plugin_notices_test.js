const assert = require('node:assert/strict')
const sent = []
const window = { webkit: { messageHandlers: { dshBridge: { postMessage: text => sent.push(JSON.parse(text)) } } } }
new Function('window', `(${PAGE_NOTICES})()`)(window)
const { Notification } = window

// Nothing is asked of the app before a plugin looks.
assert.deepEqual(sent, [])
assert.equal(Notification.permission, 'granted')
assert.equal(Notification.permission, 'granted')
assert.deepEqual(sent.splice(0), [{ kind: 'noticesUsed' }])
let answer
void Notification.requestPermission(value => { answer = value })
assert.equal(answer, 'granted')

const heard = []
const first = new Notification('Done', { body: 'All tests pass', tag: 'chat-1', data: { a: 1 } })
assert.deepEqual(sent.splice(0), [{ kind: 'notice', id: 1, title: 'Done', body: 'All tests pass', tag: 'chat-1', silent: false }])
assert.deepEqual([first.title, first.body, first.tag, first.data.a, first.onclick], ['Done', 'All tests pass', 'chat-1', 1, null])
first.onclick = () => heard.push('replaced')
first.onclick = event => heard.push(event.type)
first.addEventListener('click', () => heard.push('listener'))
window.__dshNotice(1, 'show')
window.__dshNotice(1, 'click')
assert.deepEqual(heard.splice(0), ['click', 'listener'])

const second = new Notification(7, { silent: true })
assert.deepEqual(sent.splice(0), [{ kind: 'notice', id: 2, title: '7', body: '', tag: '', silent: true }])
second.onerror = () => heard.push('error')
window.__dshNotice(2, 'error')
window.__dshNotice(2, 'click')
assert.deepEqual(heard.splice(0), ['error'])
// macOS has dropped it already.
second.close()
assert.deepEqual(sent, [])

first.onclose = () => heard.push('close')
first.close()
first.close()
assert.deepEqual(sent, [{ kind: 'noticeClosed', id: 1 }])
setTimeout(() => assert.deepEqual(heard, ['close']), 20)
assert.throws(() => new Notification(), TypeError)
