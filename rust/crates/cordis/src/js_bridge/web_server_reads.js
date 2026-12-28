// Members of rc.4's `webServer` that answer from what plugins registered in
// this worker. The app's own routes and index rows belong to the Host's server.
const INDEX_READY_MARKUP = '<script>(globalThis.__DSH_BOOT_READY__ ??= Promise.withResolvers()).resolve()</script>';

function renderIndexRow(row) {
  const attribute = (value) => value.replaceAll('&', '&amp;').replaceAll('"', '&quot;').replaceAll('<', '&lt;').replaceAll('>', '&gt;');
  const literal = (value) => value === undefined ? 'undefined' : JSON.stringify(value).replaceAll('<', '\\u003c');
  switch (row.kind) {
    case 'global': return ['head', `<script>globalThis[${literal(row.name)}] = ${literal(row.value)}</script>`];
    case 'script': return [row.placement, `<script>${row.text}</script>`];
    case 'script-src': return [row.placement, `<script src="${attribute(row.src)}"></script>`];
    case 'script-preload': return ['head', `<link rel="preload" as="script" href="${attribute(row.src)}">`];
    case 'style': return ['head', `<style>${row.text}</style>`];
    case 'html': return [row.placement, row.html];
    default: throw new Error(`webserver: unknown index injection row ${JSON.stringify(row)}`);
  }
}

function renderIndexRows(html, rows) {
  let head = '';
  let body = '';
  for (const [placement, markup] of rows.map(renderIndexRow)) {
    if (placement === 'head') head += markup;
    else body += markup;
  }
  body += INDEX_READY_MARKUP;
  const insert = (text, open, markup, missing) =>
    open === null ? missing : text.slice(0, open.index + open[0].length) + markup + text.slice(open.index + open[0].length);
  const out = head === '' ? html : insert(html, /<head(?:\s[^>]*)?>/i.exec(html), head, head + html);
  return insert(out, /<body(?:\s[^>]*)?>/i.exec(out), body, out + body);
}

const webServerReads = {
  renderIndex(html, peer) {
    return this.applyIndexTaps(renderIndexRows(String(html), this.collectIndexInjections(peer)));
  },
  async readResource(request, peer) {
    if (request.method !== 'GET' && request.method !== 'HEAD') {
      return new Response(null, { status: 405, headers: { allow: 'GET, HEAD' } });
    }
    const url = new URL(request.url);
    const responder = this.match(url.pathname)
      ?? [...webRouteCallbacks.values()].find((route) => route.__bridgeKind === 'fallback');
    if (typeof responder?.resource !== 'function') return new Response(null, { status: 404 });
    const policy = typeof responder.auth === 'function'
      ? responder.auth({ headers: request.headers, method: request.method, url, transport: 'http', signal: request.signal })
      : responder.auth;
    if (policy === 'deny') return new Response(null, { status: 403 });
    const response = await responder.resource(request, peer);
    if (request.method === 'GET') return response;
    await response.body?.cancel();
    return new Response(null, { status: response.status, statusText: response.statusText, headers: response.headers });
  },
};
