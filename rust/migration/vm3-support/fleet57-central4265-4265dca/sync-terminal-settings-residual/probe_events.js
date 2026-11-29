#!/usr/bin/env node
/* Evidence-only external $events probe. The loopback MITM injects the parent-owned
   cookie in memory; this script never receives or prints it. */
const [,, baseUrl, mode = 'mutate-locale', timeoutMsText = '6000'] = process.argv;
const timeoutMs = Number(timeoutMsText);
const out = [];
function log(kind, extra = {}) {
  const row = { utc: new Date().toISOString(), kind, ...extra };
  out.push(row);
  console.log(JSON.stringify(row));
}
function rpcBody(method, args) {
  return JSON.stringify({ type: 'client-request', rpcId: crypto.randomUUID(), method, payload: { args } });
}
async function unary(method, args) {
  const response = await fetch(`${baseUrl.replace(/\/$/, '')}/api/${method}`, {
    method: 'POST', headers: { 'content-type': 'application/json' }, body: rpcBody(method, args)
  });
  const text = await response.text();
  let value = null;
  try { value = JSON.parse(text); } catch {}
  return { status: response.status, envelopeType: value?.type, error: value?.error?.code || value?.error?.message || null, resultType: value?.result === null ? 'null' : typeof value?.result };
}
async function main() {
  const wsUrl = `${baseUrl.replace(/^http/, 'ws').replace(/\/$/, '')}/api/remote.mux`;
  const ws = new WebSocket(wsUrl);
  let opened = false;
  const streamId = crypto.randomUUID();
  const done = new Promise((resolve) => {
    const timer = setTimeout(() => resolve('timeout'), timeoutMs);
    ws.addEventListener('open', () => {
      log('websocket-open');
      ws.send(JSON.stringify({ type: 'open', streamId, endpoint: '$events', payload: { args: {} } }));
    });
    ws.addEventListener('message', async (message) => {
      let frame = null;
      try { frame = JSON.parse(String(message.data)); } catch {}
      if (!frame || frame.streamId !== streamId) return;
      if (frame.type === 'item') {
        const value = frame.value || {};
        if (value.type === 'ready') {
          log('events-ready', { clientIdPresent: Boolean(value.clientId) });
          if (!opened) {
            opened = true;
            try {
              const describe = await unary('settings/describe', {});
              log('settings-describe-probe', describe);
              if (mode === 'mutate-locale') {
                const mutation = await unary('settings/mutate', { ns: 'locale', ops: [{ op: 'set', path: ['preference'], value: 'en' }] });
                log('settings-mutate-locale-probe', mutation);
              }
            } catch (error) { log('unary-probe-exception', { error: String(error) }); }
          }
        } else if (value.type === 'emit') {
          log('events-emit', { event: value.event });
          if (value.event === 'settings/document-updated') {
            clearTimeout(timer);
            setTimeout(() => resolve('saw-settings-document-updated'), 1200);
          }
        } else {
          log('events-item-type', { itemType: value.type || null });
        }
      } else {
        log('events-frame', { frameType: frame.type, errorCode: frame.error?.code || null, errorMessage: frame.error?.message || null });
      }
    });
    ws.addEventListener('close', () => resolve('websocket-closed'));
    ws.addEventListener('error', () => log('websocket-error'));
  });
  const reason = await done;
  log('probe-finished', { reason });
  try { ws.close(); } catch {}
}
main().catch((error) => { log('fatal', { error: String(error && error.stack || error) }); process.exitCode = 1; });
