#!/usr/bin/env node
/* Minimal stdlib WebSocket probe for /api/remote.mux; no dependency install. */
import net from 'node:net';
import crypto from 'node:crypto';
import { writeFileSync } from 'node:fs';

const [urlText, cookie, outFile] = process.argv.slice(2);
if (!urlText || !cookie || !outFile) {
  console.error('usage: ws_probe.mjs <ws-url> <cookie> <out.json>');
  process.exit(2);
}
const url = new URL(urlText);
const key = crypto.randomBytes(16).toString('base64');
const socket = net.createConnection({ host: url.hostname, port: Number(url.port) });
let buffer = Buffer.alloc(0);
let upgraded = false;
const messages = [];
let done = false;
const result = { url: urlText, handshake: null, messages, error: null };
const timeout = setTimeout(() => finish(new Error('timed out waiting for stream item')), 5000);

function finish(error) {
  if (done) return;
  done = true;
  clearTimeout(timeout);
  result.error = error ? String(error.message ?? error) : null;
  writeFileSync(outFile, JSON.stringify(result, null, 2));
  socket.destroy();
  process.exit(error ? 1 : 0);
}
function succeed() {
  if (done) return;
  done = true;
  clearTimeout(timeout);
  writeFileSync(outFile, JSON.stringify(result, null, 2));
  socket.end();
  process.exit(0);
}
function maskedText(text) {
  const payload = Buffer.from(text);
  const mask = crypto.randomBytes(4);
  let header;
  if (payload.length < 126) {
    header = Buffer.from([0x81, 0x80 | payload.length]);
  } else if (payload.length < 65536) {
    header = Buffer.alloc(4);
    header[0] = 0x81; header[1] = 0x80 | 126; header.writeUInt16BE(payload.length, 2);
  } else {
    header = Buffer.alloc(10);
    header[0] = 0x81; header[1] = 0x80 | 127; header.writeBigUInt64BE(BigInt(payload.length), 2);
  }
  const masked = Buffer.alloc(payload.length);
  for (let i = 0; i < payload.length; i++) masked[i] = payload[i] ^ mask[i % 4];
  return Buffer.concat([header, mask, masked]);
}
function parseFrames() {
  for (;;) {
    if (buffer.length < 2) return;
    const first = buffer[0], second = buffer[1];
    const opcode = first & 0xf;
    const masked = Boolean(second & 0x80);
    let length = second & 0x7f;
    let offset = 2;
    if (length === 126) {
      if (buffer.length < 4) return;
      length = buffer.readUInt16BE(2); offset = 4;
    } else if (length === 127) {
      if (buffer.length < 10) return;
      length = Number(buffer.readBigUInt64BE(2)); offset = 10;
    }
    let mask;
    if (masked) {
      if (buffer.length < offset + 4) return;
      mask = buffer.subarray(offset, offset + 4); offset += 4;
    }
    if (buffer.length < offset + length) return;
    let payload = buffer.subarray(offset, offset + length);
    if (masked) {
      const unmasked = Buffer.alloc(length);
      for (let i = 0; i < length; i++) unmasked[i] = payload[i] ^ mask[i % 4];
      payload = unmasked;
    }
    buffer = buffer.subarray(offset + length);
    if (opcode === 1) {
      const text = payload.toString();
      try { messages.push(JSON.parse(text)); } catch { messages.push(text); }
      if (messages.some((message) => message && message.type === 'item' && message.streamId === 'lane-workspace-follow')) succeed();
    } else if (opcode === 9) {
      // ping: send a masked pong
      const maskKey = crypto.randomBytes(4);
      const pong = Buffer.concat([Buffer.from([0x8a, 0x80]), maskKey]);
      socket.write(pong);
    } else if (opcode === 8) {
      finish(new Error('websocket closed before stream item'));
    }
  }
}
socket.on('connect', () => {
  socket.write([
    `GET ${url.pathname}${url.search} HTTP/1.1`,
    `Host: ${url.host}`,
    'Upgrade: websocket',
    'Connection: Upgrade',
    `Sec-WebSocket-Key: ${key}`,
    'Sec-WebSocket-Version: 13',
    `Cookie: ${cookie}`,
    `Origin: http://${url.host}`,
    '\r\n',
  ].join('\r\n'));
});
socket.on('data', (chunk) => {
  buffer = Buffer.concat([buffer, chunk]);
  if (!upgraded) {
    const end = buffer.indexOf('\r\n\r\n');
    if (end < 0) return;
    const head = buffer.subarray(0, end).toString();
    result.handshake = head.split('\r\n')[0];
    if (!result.handshake.includes('101')) return finish(new Error(`unexpected handshake: ${result.handshake}`));
    upgraded = true;
    buffer = buffer.subarray(end + 4);
    socket.write(maskedText(JSON.stringify({type:'open',streamId:'lane-workspace-follow',endpoint:'workspace/follow',payload:{args:{}}})));
  }
  parseFrames();
});
socket.on('error', finish);
