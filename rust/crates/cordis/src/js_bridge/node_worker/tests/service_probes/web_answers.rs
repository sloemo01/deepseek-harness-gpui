//! How a plugin's request handler answers: whole when it ends at once, piece
//! by piece while it still writes. The way to the client is tested in the web
//! server's `js_mirror`.

use super::*;

#[test]
fn an_answer_goes_whole_or_in_pieces() {
    run_worker_module_driver("web-answers", DRIVER, "web-answers-passed");
}

const DRIVER: &str = r#"
try {
  const assert = (await import('node:assert/strict')).default;
  const { pipeline } = await import('node:stream/promises');
  const wait = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
  const clients = new Map();
  let delay = 0;
  hostServiceCall = async (service, { socketId, dataBase64 }) => {
    const client = clients.get(socketId);
    if (delay > 0) await wait(delay);
    if (client.left) throw new Error('web upgrade socket transport is closed');
    const operation = service.replace('webUpgradeSocket/', '');
    if (operation === 'write') client.pieces.push(Buffer.from(dataBase64, 'base64'));
    else client.over = operation;
  };
  const ask = async (route, { method = 'GET', body, stream = true } = {}) => {
    const id = `request-${clients.size}`;
    const client = { pieces: [], text: () => Buffer.concat(client.pieces).toString() };
    clients.set(id, client);
    webRouteCallbacks.set('tested', route);
    client.answer = await handleInvokeWebRoute({ callbackId: 'tested', request: {
      method, url: '/x?q=1', headers: [['host', 'h'], ['x-a', '1'], ['x-a', '2']],
      bodyBase64: body && Buffer.from(body).toString('base64'), streamId: stream ? id : undefined,
    } });
    client.whole = () => Buffer.from(client.answer.bodyBase64 ?? '', 'base64').toString();
    client.leave = () => { client.left = true; deliverUpgradeSocketEvent({ socketId: id, event: 'gone' }); };
    return client;
  };
  const by = (handler) => ({ handler });
  const pins = () => handleIdleCensus().pins.join().includes('open web answer');

  // Ended at once: whole, with everything `writeHead` was given.
  let client = await ask(by((req, res) => { res.writeHead(201, 'Made', { 'X-B': 1 }); res.write('a'); res.end('b'); }));
  assert.deepEqual(client.answer, { status: 201, statusText: 'Made', headers: [['x-b', '1']], bodyBase64: 'YWI=' });
  assert.equal(pins(), false);
  client = await ask(by(async (req, res) => {
    let text = '';
    for await (const part of req) text += part;
    res.setHeader('set-cookie', ['a=1', 'b=2']).appendHeader('Set-Cookie', 'c=3');
    res.end([text, req.method, req.url, req.headers['x-a'], req.rawHeaders.length, req.socket.destroyed].join());
  }), { method: 'POST', body: 'hey' });
  assert.equal(client.whole(), 'hey,POST,/x?q=1,1,2,6,false');
  assert.deepEqual(client.answer.headers, [['set-cookie', 'a=1'], ['set-cookie', 'b=2'], ['set-cookie', 'c=3']]);

  // Events go out as they are written, and the plugin hears its client leave.
  const heard = [];
  let late;
  client = await ask(by((req, res) => {
    late = res;
    res.writeHead(200, { 'content-type': 'text/event-stream' });
    let count = 0;
    const timer = setInterval(() => res.write(`data: ${++count}\n\n`), 5);
    req.on('close', () => { heard.push(`request ${req.aborted}`); clearInterval(timer); });
    res.on('close', () => heard.push(`answer ${res.writableEnded}`));
    res.write('data: 0\n\n');
  }));
  assert.deepEqual(client.answer, { status: 200, statusText: undefined, headers: [['content-type', 'text/event-stream']], streamed: true });
  while (client.pieces.length < 3) await wait(5);
  assert.match(client.text(), /^data: 0\n\ndata: 1\n\ndata: 2/);
  assert.equal(pins(), true);
  client.leave();
  await wait(10);
  assert.deepEqual(heard.sort(), ['answer false', 'request true']);
  assert.equal(pins(), false);
  assert.equal(late.write('x', (error) => heard.push(error.code)), false);
  late.end('y');
  await wait(5);
  assert.equal(heard.at(-1), 'ERR_STREAM_DESTROYED');

  // The head goes ahead, and the end comes through.
  const finished = [];
  client = await ask(by((req, res) => {
    req.on('close', () => finished.push('request'));
    res.on('finish', () => finished.push('answer'));
    res.flushHeaders();
    setTimeout(() => res.end('late'), 30);
  }));
  assert.deepEqual([client.answer.streamed, client.text()], [true, '']);
  while (client.over === undefined) await wait(5);
  await wait(5);
  assert.deepEqual([client.text(), client.over, finished], ['late', 'end', ['answer', 'request']]);

  // A writer waits for a slow client, by hand and in a pipeline.
  delay = 2;
  let waited = 0;
  const part = Buffer.alloc(64 * 1024, 97);
  client = await ask(by(async (req, res) => {
    for (let i = 0; i < 20; i += 1) {
      if (res.write(part)) continue;
      waited += 1;
      assert.equal(res.writableNeedDrain, true);
      await new Promise((resolve) => res.once('drain', resolve));
    }
    await pipeline(Readable.from([part, part]), res);
  }));
  while (client.over === undefined) await wait(5);
  delay = 0;
  assert.ok(waited > 5, `waited ${waited} times`);
  assert.deepEqual([client.text().length, client.over], [22 * part.length, 'end']);
  // One large piece crosses in several.
  client = await ask(by((req, res) => { res.write(Buffer.alloc(3 << 20)); setTimeout(() => res.end('!'), 5); }));
  while (client.over === undefined) await wait(5);
  assert.deepEqual([client.text().length, client.pieces[0].length], [(3 << 20) + 1, 1 << 20]);

  // A failure is a 400 before the answer began, and a broken answer after.
  assert.deepEqual((await ask(by(() => { throw new Error('test failure'); }))).answer, { status: 400, headers: [] });
  client = await ask(by(async (req, res) => { res.write('part'); await wait(20); throw new Error('late test failure'); }));
  while (client.over === undefined) await wait(5);
  assert.deepEqual([client.answer.streamed, client.over], [true, 'destroy']);
  client = await ask(by((req, res) => { res.write('part'); setTimeout(() => req.socket.destroy(), 20); }));
  while (client.over === undefined) await wait(5);
  assert.equal(client.over, 'destroy');

  // Without a way for pieces, and for HEAD, the answer waits for its end.
  const slow = by((req, res) => { res.write('a'); setTimeout(() => res.end('b'), 20); });
  assert.equal((await ask(slow, { stream: false })).whole(), 'ab');
  assert.equal((await ask(slow, { method: 'HEAD' })).answer.streamed, undefined);
  assert.deepEqual((await ask({ request: async () => true })).answer, { status: 404, headers: [], passed: true });

  // A Fetch answer: whole, in pieces, and given up with its client.
  client = await ask({ resource: async (request) => new Response(new URL(request.url).search, { status: 203, headers: [['set-cookie', 'a=1'], ['set-cookie', 'b=2']] }) });
  assert.deepEqual([client.answer.status, client.whole(), client.answer.headers.filter(([name]) => name === 'set-cookie').length], [203, '?q=1', 2]);
  let source;
  let signal;
  let cancelled = false;
  client = await ask({ resource: async (request) => {
    signal = request.signal;
    return new Response(new ReadableStream({ start(controller) { source = controller; controller.enqueue(Buffer.from('one')); }, cancel() { cancelled = true; } }));
  } });
  source.enqueue(Buffer.from('two'));
  while (client.text() !== 'onetwo') await wait(5);
  client.leave();
  await wait(5);
  assert.deepEqual([signal.aborted, cancelled, pins()], [true, true, false]);
  assert.equal((await ask({ resource: async () => new Response(null, { status: 204 }) })).answer.status, 204);
  assert.deepEqual((await ask({ resource: async () => { throw new Error('test failure'); } })).answer, { status: 400, headers: [] });
  console.log('web-answers-passed');
  process.exit(0);
} catch (error) { console.error(error); process.exit(1); }
"#;
