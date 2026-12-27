// One HTTP exchange as a plugin's handler sees it: Node's request and response
// over what the Host sent. An answer that is complete at once goes back whole.
// One that is still being written goes to the Host in pieces, over the channel
// that also carries plugin WebSockets, and the Host tells when the client left.
const openWebExchanges = new Map();
const WEB_ANSWER_GRACE_MS = 10;
const WEB_ANSWER_WHOLE_BYTES = 256 * 1024;
const WEB_ANSWER_HIGH_WATER_BYTES = 64 * 1024;
const WEB_ANSWER_PIECE_BYTES = 1024 * 1024;

// The pieces of one answer, in order and one at a time: the Host takes the
// next one when the client has room for it.
function makeWebAnswerPipe(streamId, { drain, gone }) {
  const queue = [];
  let queued = 0;
  let waiting = false;
  let sending = false;
  let closed = false;
  let ended;
  const call = (operation, params) => hostServiceCall(`webUpgradeSocket/${operation}`, { socketId: streamId, ...params });
  const send = async () => {
    if (sending) return;
    sending = true;
    try {
      while (!closed && queue.length > 0) {
        const batch = [];
        let size = 0;
        while (queue.length > 0 && (batch.length === 0 || size + queue[0].bytes.length <= WEB_ANSWER_PIECE_BYTES)) {
          size += queue[0].bytes.length;
          batch.push(queue.shift());
        }
        await call('write', { dataBase64: Buffer.concat(batch.map((item) => item.bytes)).toString('base64') });
        queued -= size;
        for (const item of batch) item.taken?.();
        if (waiting && queued === 0 && ended === undefined && !closed) {
          waiting = false;
          drain();
        }
      }
      if (!closed && ended !== undefined) {
        await call('end');
        closed = true;
        ended();
      }
    } catch {
      if (!closed) {
        closed = true;
        gone();
      }
    } finally {
      sending = false;
    }
  };
  return {
    // Whether the writer may go on at once, as `write` returns it.
    push(bytes, taken) {
      for (let at = 0; at < bytes.length; at += WEB_ANSWER_PIECE_BYTES) {
        const last = at + WEB_ANSWER_PIECE_BYTES >= bytes.length;
        queue.push({ bytes: bytes.subarray(at, at + WEB_ANSWER_PIECE_BYTES), taken: last ? taken : undefined });
      }
      if (bytes.length === 0) taken?.();
      queued += bytes.length;
      waiting ||= queued >= WEB_ANSWER_HIGH_WATER_BYTES;
      void send();
      return !waiting;
    },
    get queued() { return queued; },
    get waiting() { return waiting; },
    end(done) {
      ended = done;
      void send();
    },
    // The client sees a broken answer, not a complete one.
    cut() {
      if (closed) return;
      closed = true;
      void call('destroy').catch(() => undefined);
    },
    close() { closed = true; },
  };
}

// What node's socket tells about its two ends. The Host names an end as
// `ip:port`. A Host bound to this machine alone has no callers from elsewhere.
function socketEnds(facts) {
  const end = (text) => {
    const [, bracketed, plain, port] = /^(?:\[(.*)\]|(.*)):(\d+)$/.exec(text ?? '') ?? [];
    return port === undefined ? undefined : { address: bracketed ?? plain, port: Number(port) };
  };
  const loopbackBind = isLoopbackBindHost(bridgeBindHost);
  const remote = end(facts?.remoteAddr);
  const local = end(facts?.localAddr);
  const remoteAddress = remote?.address ?? (loopbackBind ? '127.0.0.1' : undefined);
  const family = remoteAddress === undefined ? undefined : remoteAddress.includes(':') ? 'IPv6' : 'IPv4';
  return {
    remoteAddress,
    remotePort: remote?.port,
    remoteFamily: family,
    localAddress: local?.address ?? (loopbackBind ? bridgeBindHost : undefined),
    localPort: local?.port ?? (URL.canParse(webAppUrl) ? Number(new URL(webAppUrl).port) || undefined : undefined),
    localFamily: family,
  };
}

function makeSyntheticNodeExchange(method, target, headerList, bodyBytes, facts = {}) {
  const headerObject = Object.create(null);
  for (const [name, value] of headerList) {
    const key = name.toLowerCase();
    if (headerObject[key] === undefined) headerObject[key] = value;
    else if (Array.isArray(headerObject[key])) headerObject[key].push(value);
    else headerObject[key] = [headerObject[key], value];
  }
  const streamId = typeof facts.streamId === 'string' && facts.streamId !== '' ? facts.streamId : undefined;
  const socket = new EventEmitter();
  Object.assign(socket, {
    destroyed: false,
    ...socketEnds(facts),
    destroy() {
      leave(true);
      return socket;
    },
  });
  for (const name of ['setTimeout', 'setNoDelay', 'setKeepAlive', 'ref', 'unref']) socket[name] = () => socket;

  // The Host has already bounded and buffered the body. One Readable of one
  // chunk gives its events, resume and pause, and async iteration.
  const req = Readable.from(
    bodyBytes !== undefined && bodyBytes.length > 0 ? [bodyBytes] : [],
    { objectMode: false },
  );
  // A request given up before its end takes the connection with it. Node also
  // destroys one that was read to the end, which leaves the connection alone.
  const destroyRequest = req.destroy.bind(req);
  req.destroy = (error) => {
    const early = !req.readableEnded && !req.destroyed;
    destroyRequest(error);
    if (early) leave(true);
    return req;
  };
  Object.assign(req, {
    method,
    url: target,
    headers: headerObject,
    rawHeaders: headerList.flat(),
    httpVersion: '1.1',
    httpVersionMajor: 1,
    httpVersionMinor: 1,
    complete: true,
    aborted: false,
    socket,
    connection: socket,
    setTimeout() { return req; },
  });

  let settle;
  const settled = new Promise((resolve) => { settle = resolve; });
  let begun;
  // Resolves when the head has to go ahead of the rest.
  const streaming = new Promise((resolve) => { begun = resolve; });
  const headers = new Map();
  const state = {
    status: 200,
    statusText: undefined,
    chunks: [],
    buffered: 0,
    ended: false,
    headersSent: false,
    destroyed: false,
    finishEmitted: false,
    closeEmitted: false,
    get headers() {
      return [...headers].flatMap(([name, value]) =>
        (Array.isArray(value) ? value : [value]).map((item) => [name, String(item)]));
    },
  };
  const emitter = new EventEmitter();
  let pipe;
  let grace;

  const forget = () => {
    clearTimeout(grace);
    if (streamId !== undefined) openWebExchanges.delete(streamId);
  };
  const completeExchange = (closeOnly) => {
    forget();
    if (!state.finishEmitted && closeOnly !== true) {
      state.finishEmitted = true;
      emitter.emit('finish');
      // Node lets a body that nobody read run out, which closes the request.
      if (!req.readableEnded && !req.destroyed) req.resume();
    }
    if (!state.closeEmitted) {
      state.closeEmitted = true;
      state.destroyed = true;
      emitter.emit('close');
    }
    settle();
  };
  // The connection is gone, by the client or by the plugin.
  const leave = (byPlugin) => {
    if (socket.destroyed) return;
    socket.destroyed = true;
    if (byPlugin === true) pipe?.cut();
    else pipe?.close();
    socket.emit('close', false);
    state.destroyed = true;
    if (!state.closeEmitted) completeExchange(true);
    if (!req.readableEnded && !req.destroyed) {
      req.aborted = true;
      req.emit('aborted');
      destroyRequest(req.listenerCount('error') > 0 ? Object.assign(new Error('aborted'), { code: 'ECONNRESET' }) : undefined);
    }
  };
  const begin = () => {
    clearTimeout(grace);
    if (pipe !== undefined || state.ended || state.destroyed) return;
    pipe = makeWebAnswerPipe(streamId, { drain: () => emitter.emit('drain'), gone: leave });
    for (const chunk of state.chunks.splice(0)) pipe.push(chunk);
    begun(true);
  };
  // A handler that ends its answer soon gives it back whole.
  const advance = () => {
    if (streamId === undefined || method === 'HEAD' || pipe !== undefined) return;
    if (state.buffered >= WEB_ANSWER_WHOLE_BYTES) begin();
    else grace ??= setTimeout(begin, WEB_ANSWER_GRACE_MS);
  };
  if (streamId !== undefined) openWebExchanges.set(streamId, leave);

  // node:http accepts strings, Buffer, every TypedArray and DataView. The copy
  // keeps a small view from holding its owner's whole buffer.
  const bytesOf = (chunk, encoding) => {
    if (typeof chunk === 'string') return Buffer.from(chunk, typeof encoding === 'string' ? encoding : 'utf8');
    if (chunk instanceof Uint8Array) return Buffer.from(chunk);
    if (ArrayBuffer.isView(chunk)) return Buffer.from(new Uint8Array(chunk.buffer, chunk.byteOffset, chunk.byteLength));
    throw new TypeError('The "chunk" argument must be of type string or an instance of Buffer, TypedArray, or DataView.');
  };
  // Whether the answer took the chunk; one that is over tells the writer.
  const refuse = (callback) => {
    if (!state.ended && !state.destroyed) return false;
    const error = new Error('write after end');
    error.code = state.destroyed ? 'ERR_STREAM_DESTROYED' : 'ERR_STREAM_WRITE_AFTER_END';
    // Node keeps quiet once the client has left: a timer may write once more.
    const silent = state.destroyed;
    queueMicrotask(() => {
      callback?.(error);
      if (!silent && callback === undefined) emitter.emit('error', error);
    });
    return true;
  };
  const res = {
    req,
    get statusCode() { return state.status; },
    set statusCode(value) { state.status = value; },
    get statusMessage() { return state.statusText; },
    set statusMessage(value) { state.statusText = value; },
    get headersSent() { return state.headersSent; },
    get writable() { return !state.destroyed && !state.ended; },
    get destroyed() { return state.destroyed; },
    get closed() { return state.closeEmitted; },
    get finished() { return state.ended; },
    get writableEnded() { return state.ended; },
    get writableFinished() { return state.finishEmitted; },
    get writableLength() { return pipe?.queued ?? 0; },
    get writableNeedDrain() { return pipe?.waiting === true && !state.ended; },
    get writableHighWaterMark() { return WEB_ANSWER_HIGH_WATER_BYTES; },
    get socket() { return socket; },
    get connection() { return socket; },
    setHeader(name, value) {
      headers.set(name.toLowerCase(), Array.isArray(value) ? [...value] : value);
      return res;
    },
    appendHeader(name, value) {
      const key = name.toLowerCase();
      headers.set(key, headers.has(key) ? [headers.get(key), value].flat() : value);
      return res;
    },
    getHeader(name) { return headers.get(name.toLowerCase()); },
    getHeaders() { return Object.assign(Object.create(null), Object.fromEntries(headers)); },
    getHeaderNames() { return [...headers.keys()]; },
    hasHeader(name) { return headers.has(name.toLowerCase()); },
    removeHeader(name) { headers.delete(name.toLowerCase()); },
    writeHead(status, reason, fields) {
      state.status = status;
      if (typeof reason === 'string') state.statusText = reason;
      else fields ??= reason;
      if (Array.isArray(fields)) {
        const pairs = fields.length > 0 && Array.isArray(fields[0])
          ? fields
          : fields.flatMap((name, at) => (at % 2 === 0 ? [[name, fields[at + 1]]] : []));
        for (const name of new Set(pairs.map(([name]) => name))) res.removeHeader(name);
        for (const [name, value] of pairs) res.appendHeader(name, value);
      } else if (fields && typeof fields === 'object') {
        for (const [name, value] of Object.entries(fields)) {
          if (value !== undefined) res.setHeader(name, value);
        }
      }
      state.headersSent = true;
      return res;
    },
    flushHeaders() {
      state.headersSent = true;
      advance();
    },
    setTimeout() { return res; },
    cork() {},
    uncork() {},
    write(chunk, encoding, callback) {
      if (typeof encoding === 'function') {
        callback = encoding;
        encoding = undefined;
      }
      if (chunk === undefined || chunk === null) {
        if (callback) queueMicrotask(callback);
        return true;
      }
      if (refuse(callback)) return false;
      const bytes = bytesOf(chunk, encoding);
      state.headersSent = true;
      if (pipe !== undefined) return pipe.push(bytes, callback);
      state.chunks.push(bytes);
      state.buffered += bytes.length;
      if (callback) queueMicrotask(callback);
      advance();
      return pipe === undefined || !pipe.waiting;
    },
    end(chunk, encoding, callback) {
      if (typeof chunk === 'function') {
        callback = chunk;
        chunk = undefined;
      } else if (typeof encoding === 'function') {
        callback = encoding;
        encoding = undefined;
      }
      if (chunk !== undefined && chunk !== null && !refuse()) {
        const bytes = bytesOf(chunk, encoding);
        if (pipe !== undefined) pipe.push(bytes);
        else state.chunks.push(bytes);
      }
      if (callback) {
        if (state.finishEmitted) queueMicrotask(callback);
        else emitter.once('finish', callback);
      }
      if (!state.ended && !state.destroyed) {
        state.ended = true;
        state.headersSent = true;
        clearTimeout(grace);
        if (pipe !== undefined) pipe.end(() => completeExchange(false));
        else queueMicrotask(() => completeExchange(false));
      }
      return res;
    },
    destroy(error) {
      if (!state.destroyed) {
        state.destroyed = true;
        state.ended = true;
        if (error instanceof Error && emitter.listenerCount('error') > 0) queueMicrotask(() => emitter.emit('error', error));
        queueMicrotask(() => leave(true));
      }
      return res;
    },
    emit(event, ...args) { return emitter.emit(event, ...args); },
    listenerCount(event) { return emitter.listenerCount(event); },
    listeners(event) { return emitter.listeners(event); },
  };
  for (const name of ['on', 'once', 'off', 'addListener', 'removeListener', 'removeAllListeners', 'prependListener', 'prependOnceListener', 'setMaxListeners']) {
    res[name] = (...args) => {
      emitter[name](...args);
      return res;
    };
  }
  return { req, res, state, settled, streaming, forget };
}

// Write a Fetch answer as the original does: its head at once, then its body
// as it comes. `closed` tells that the client left.
async function writeFetchResponse(res, response, head, closed) {
  const fields = [];
  if (response.headers && typeof response.headers.forEach === 'function') {
    response.headers.forEach((value, name) => {
      // Fetch Headers join set-cookie; each stays a line of its own.
      if (name !== 'set-cookie' || typeof response.headers.getSetCookie !== 'function') fields.push([name, value]);
    });
    for (const cookie of response.headers.getSetCookie?.() ?? []) fields.push(['set-cookie', cookie]);
  }
  res.writeHead(response.status ?? 200, response.statusText || undefined, fields);
  const { body } = response;
  if (body === null || body === undefined) return;
  if (typeof body.getReader !== 'function') {
    res.write(Buffer.from(await response.arrayBuffer()));
    return;
  }
  if (head) {
    await body.cancel();
    return;
  }
  res.flushHeaders();
  const reader = body.getReader();
  const cancel = () => void reader.cancel().catch(() => undefined);
  if (closed.aborted) cancel();
  else closed.addEventListener('abort', cancel, { once: true });
  for (let part = await reader.read(); !part.done; part = await reader.read()) {
    if (!res.write(part.value) && !closed.aborted) {
      await new Promise((resolve) => {
        const go = () => {
          res.off('drain', go);
          closed.removeEventListener('abort', go);
          resolve();
        };
        res.on('drain', go);
        closed.addEventListener('abort', go);
      });
    }
  }
  closed.removeEventListener('abort', cancel);
}

// Run a handler and give the Host its answer: whole, or its head while the
// rest still comes. `run` returns true when it leaves the request to the Host.
async function answerWebExchange(exchange, run) {
  const { res, state, settled, streaming, forget } = exchange;
  const failed = (error) => writeErr(`web route handler failed: ${error?.message ?? error}`);
  const work = (async () => await run() === true)().then((passed) => ({ passed }), (error) => ({ error: error ?? new Error('no reason given') }));
  const first = await Promise.race([work, streaming]);
  if (first !== true) {
    if (first.error !== undefined) {
      failed(first.error);
      // A failure before the answer is complete is a 400, as in the original.
      if (!state.ended) {
        forget();
        return { status: 400, headers: [] };
      }
    } else if (first.passed && !state.ended) {
      forget();
      return { status: 404, headers: [], passed: true };
    }
    if (await Promise.race([settled, streaming]) !== true) {
      return {
        status: state.status,
        statusText: state.statusText,
        headers: state.headers,
        ...await webRouteBody(Buffer.concat(state.chunks)),
      };
    }
  }
  void work.then(({ error }) => {
    if (error === undefined) return;
    failed(error);
    res.destroy();
  });
  return { status: state.status, statusText: state.statusText, headers: state.headers, streamed: true };
}
