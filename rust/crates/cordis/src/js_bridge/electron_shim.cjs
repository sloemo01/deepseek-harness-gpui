'use strict';
/**
 * Electron main-process compatibility surface for plugins running in the dsh
 * Node.js plugin host.
 *
 * The oracle desktop runs its plugin host as the Electron executable in
 * ELECTRON_RUN_AS_NODE mode. That mode is a plain Node.js runtime with no
 * BrowserWindow/app lifecycle, so this module deliberately exposes only the
 * headless-meaningful surface:
 *
 *   - `shell.openExternal` / `openPath` / `showItemInFolder` / `trashItem`
 *     use the real OS opener/trash facilities;
 *   - `clipboard` implements Electron 44's promise-based clipboard contract
 *     (`read`, `write`, `readText`, `writeText`, `has`, `clear`,
 *     `ClipboardItem`, and the Linux `selection` clipboard) through native
 *     platform clipboard facilities;
 *   - every other documented Electron main-process export is present but
 *     fail-loud, matching the oracle's unavailable-surface contract as closely
 *     as a provided module can.
 *
 * Clipboard payloads are never cached by this shim. Each operation owns only
 * its in-flight buffers, consumes helper stdout incrementally with a 64 MiB
 * kill-switch rather than unbounded backpressure debt, caps malformed clipboard
 * format fan-out at 256 formats, and removes every temporary payload file in a
 * finally path. Larger or malformed clipboard payloads fail loudly.
 *
 * `process.versions.electron` deliberately remains undefined in the worker:
 * it is a genuine Node.js runtime, so feature detection must not propagate
 * ELECTRON_RUN_AS_NODE into plugin grandchildren.
 */

const { spawn, spawnSync } = require('node:child_process');
const { EventEmitter } = require('node:events');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { Blob } = require('node:buffer');

const BOOKMARK_TYPE = 'electron application/bookmark';
const RAW_OSCB_TYPE_PREFIX = 'electron application/osclipboard;format=';
const MAX_CLIPBOARD_BYTES = 64 * 1024 * 1024;
const MAX_CLIPBOARD_FORMATS = 256;
const CLIPBOARD_OPERATION_TIMEOUT_MS = 10_000;

function clipboardError(message, code = 'ERR_ELECTRON_CLIPBOARD_UNAVAILABLE') {
  const error = new Error(message);
  error.code = code;
  return error;
}

function validateMimeType(type, caller) {
  if (typeof type !== 'string' || type.length === 0 || type.length > 1024 || /[\r\n\0]/.test(type)) {
    throw new TypeError(caller + ' expects a non-empty MIME type string without control characters');
  }
}

function parseRawOsFormat(type) {
  validateMimeType(type, 'clipboard format');
  const match = /^electron application\/osclipboard;format="((?:[^"\\]|\\.)*)"$/i.exec(type);
  if (!match) return undefined;
  return match[1].replace(/\\([\\"])/g, '$1');
}

function quoteRawOsFormat(format) {
  return RAW_OSCB_TYPE_PREFIX + '"' + format.replace(/([\\"])/g, '\\$1') + '"';
}

function looksLikeMime(format) {
  return /^(?:web\s+)?[a-z0-9!#$&^_.+-]+\/[a-z0-9!#$&^_.+-]+(?:\s*;.*)?$/i.test(format);
}

const PLATFORM_FORMATS = {
  darwin: {
    'text/plain': 'public.utf8-plain-text',
    'text/html': 'public.html',
    'text/rtf': 'public.rtf',
    'image/png': 'public.png',
    'image/jpeg': 'public.jpeg',
  },
  win32: {
    'text/plain': 'UnicodeText',
    'text/html': 'HTML Format',
    'text/rtf': 'Rich Text Format',
    'image/png': 'PNG',
    'image/jpeg': 'JPEG',
  },
  linux: {
    'text/plain': 'text/plain',
    'text/html': 'text/html',
    'text/rtf': 'text/rtf',
    'image/png': 'image/png',
    'image/jpeg': 'image/jpeg',
  },
};

function platformKey() {
  if (process.platform === 'darwin') return 'darwin';
  if (process.platform === 'win32') return 'win32';
  return 'linux';
}

function osFormatForMime(type) {
  const raw = parseRawOsFormat(type);
  if (raw !== undefined) {
    if (raw.length === 0 || raw.length > 1024 || /[\r\n\0]/.test(raw)) {
      throw new TypeError('clipboard raw OS format must be non-empty and contain no control characters');
    }
    return raw;
  }
  if (type.toLowerCase() === BOOKMARK_TYPE) return BOOKMARK_TYPE;
  const mapped = PLATFORM_FORMATS[platformKey()][type.toLowerCase()];
  return mapped ?? type;
}

function mimeForOsFormat(format) {
  const mappings = PLATFORM_FORMATS[platformKey()];
  for (const [mime, osFormat] of Object.entries(mappings)) {
    if (osFormat === format) return mime;
  }
  if (format === BOOKMARK_TYPE) return BOOKMARK_TYPE;
  // Linux clipboard targets are already MIME strings. macOS also preserves
  // dynamic MIME strings alongside their synthesized `dyn.` UTI, so exposing
  // the original MIME keeps custom web formats round-trippable.
  if (looksLikeMime(format) && !format.startsWith('dyn.')) return format.toLowerCase();
  return quoteRawOsFormat(format);
}

function validateBookmark(value, caller) {
  if (typeof value !== 'object' || value === null || Array.isArray(value)
    || typeof value.title !== 'string' || typeof value.url !== 'string') {
    throw new TypeError(caller + ' expects ' + BOOKMARK_TYPE + ' to be { title: string, url: string }');
  }
  return { title: value.title, url: value.url };
}

function isBlob(value) {
  return value instanceof Blob
    || (typeof value === 'object' && value !== null && typeof value.arrayBuffer === 'function'
      && typeof value.text === 'function' && typeof value.type === 'string' && typeof value.size === 'number');
}

function validateClipboardPayload(type, payload, caller) {
  if (type.toLowerCase() === BOOKMARK_TYPE) {
    validateBookmark(payload, caller);
    return;
  }
  if (typeof payload === 'string' || isBlob(payload)) return;
  if (payload && typeof payload.then === 'function') return;
  throw new TypeError(caller + ' expects string, Blob, promise, or bookmark payloads');
}

/** Electron-compatible ClipboardItem. Constructed string payloads are
 * normalized to Blobs by getType, matching the Electron 44 type contract. */
class ClipboardItem {
  constructor(items) {
    if (typeof items !== 'object' || items === null || Array.isArray(items)) {
      throw new TypeError('ClipboardItem expects a record of MIME type payloads');
    }
    const values = new Map();
    for (const [type, payload] of Object.entries(items)) {
      validateMimeType(type, 'ClipboardItem');
      validateClipboardPayload(type, payload, 'ClipboardItem');
      values.set(type, payload);
    }
    Object.defineProperty(this, 'types', {
      value: Object.freeze(Array.from(values.keys())),
      enumerable: true,
    });
    Object.defineProperty(this, '_values', { value: values });
  }

  async getType(type) {
    validateMimeType(type, 'ClipboardItem.getType');
    if (!this._values.has(type)) {
      throw new Error('ClipboardItem does not contain type ' + type);
    }
    let payload = this._values.get(type);
    if (payload && typeof payload.then === 'function') payload = await payload;
    if (type.toLowerCase() === BOOKMARK_TYPE) return validateBookmark(payload, 'ClipboardItem.getType');
    if (isBlob(payload)) return payload;
    if (typeof payload === 'string') return new Blob([payload], { type });
    throw new TypeError('ClipboardItem payload for ' + type + ' did not resolve to a string or Blob');
  }
}

function commandAvailable(command) {
  try {
    if (process.platform === 'win32') {
      return spawnSync('where.exe', [command], { stdio: 'ignore' }).status === 0;
    }
    return spawnSync('sh', ['-c', 'command -v "$1" >/dev/null 2>&1', 'sh', command], { stdio: 'ignore' }).status === 0;
  } catch {
    return false;
  }
}

function runCapture(command, args, options = {}) {
  return new Promise((resolve, reject) => {
    let child;
    try {
      child = spawn(command, args, { stdio: ['pipe', 'pipe', 'pipe'], ...(options.env === undefined ? {} : { env: options.env }) });
    } catch (error) {
      reject(error);
      return;
    }
    const stdout = [];
    const stderr = [];
    let stdoutBytes = 0;
    let stderrBytes = 0;
    let finished = false;
    const fail = (error) => {
      if (finished) return;
      finished = true;
      clearTimeout(timer);
      reject(error);
    };
    const timer = setTimeout(() => {
      child.kill('SIGKILL');
      fail(clipboardError('clipboard operation timed out in ' + command));
    }, CLIPBOARD_OPERATION_TIMEOUT_MS);
    child.stdout.on('data', (chunk) => {
      stdoutBytes += chunk.length;
      if (stdoutBytes > MAX_CLIPBOARD_BYTES) {
        child.kill('SIGKILL');
        fail(clipboardError('clipboard payload exceeds the 64 MiB bridge safety budget'));
        return;
      }
      stdout.push(chunk);
    });
    child.stderr.on('data', (chunk) => {
      stderrBytes += chunk.length;
      if (stderrBytes <= 64 * 1024) stderr.push(chunk);
    });
    child.once('error', fail);
    child.once('close', (code, signal) => {
      if (finished) return;
      finished = true;
      clearTimeout(timer);
      if (code === 0) {
        resolve(Buffer.concat(stdout));
      } else {
        const detail = Buffer.concat(stderr).toString('utf8').trim();
        reject(clipboardError(
          'clipboard command ' + command + ' failed' + (signal ? ' with ' + signal : ' with exit ' + code)
          + (detail ? ': ' + detail : '')
        ));
      }
    });
    const input = options.input;
    if (input !== undefined) {
      child.stdin.once('error', () => {});
      child.stdin.end(input);
    } else {
      child.stdin.end();
    }
  });
}

function runCaptureSync(command, args, options = {}) {
  const result = spawnSync(command, args, {
    input: options.input,
    timeout: CLIPBOARD_OPERATION_TIMEOUT_MS,
    maxBuffer: 1024 * 1024,
  });
  if (result.error) throw result.error;
  if (result.status !== 0) {
    const detail = typeof result.stderr === 'string' ? result.stderr.trim() : Buffer.from(result.stderr || []).toString('utf8').trim();
    throw clipboardError('clipboard command ' + command + ' failed with exit ' + result.status + (detail ? ': ' + detail : ''));
  }
}

async function writeTemporaryPayload(payload) {
  const dir = await fs.promises.mkdtemp(path.join(os.tmpdir(), 'dsh-electron-clipboard-'));
  const file = path.join(dir, 'payload.json');
  await fs.promises.writeFile(file, JSON.stringify(payload), { mode: 0o600 });
  return {
    file,
    async cleanup() {
      await fs.promises.rm(dir, { recursive: true, force: true }).catch(() => undefined);
    },
  };
}

const MACOS_PASTEBOARD_SCRIPT = String.raw`
ObjC.import('AppKit');
ObjC.import('Foundation');

function writeJson(value) {
  const text = $.NSString.alloc.initWithUTF8String(JSON.stringify(value));
  $.NSFileHandle.fileHandleWithStandardOutput.writeData(text.dataUsingEncoding($.NSUTF8StringEncoding));
}

function readPayload(file) {
  const text = $.NSString.stringWithContentsOfFileEncodingError(file, $.NSUTF8StringEncoding, null);
  if (!text) throw new Error('clipboard payload file is unreadable');
  return JSON.parse(text.js);
}

function nsDataFromBase64(base64) {
  const encoded = $.NSString.alloc.initWithUTF8String(base64);
  return $.NSData.alloc.initWithBase64EncodedStringOptions(encoded, 0);
}

function run(argv) {
  const mode = argv[0];
  const pasteboard = $.NSPasteboard.generalPasteboard;
  if (mode === 'clear') {
    pasteboard.clearContents;
    writeJson({ ok: true });
    return;
  }
  if (mode === 'list') {
    const items = [];
    const types = pasteboard.types;
    const count = types ? types.count : 0;
    for (let index = 0; index < count; index += 1) {
      const format = types.objectAtIndex(index).js;
      const data = pasteboard.dataForType(format);
      if (data) items.push({ format, base64: data.base64EncodedStringWithOptions(0).js });
    }
    writeJson({ items });
    return;
  }
  if (mode === 'write') {
    const payload = readPayload(argv[1]);
    pasteboard.clearContents;
    const failed = [];
    for (const entry of payload.entries) {
      const data = nsDataFromBase64(entry.base64);
      if (!data || !pasteboard.setDataForType(data, entry.format)) failed.push(entry.format);
    }
    writeJson({ ok: failed.length === 0, failed });
    return;
  }
  throw new Error('unknown pasteboard mode ' + mode);
}
`;

function parseJsonOutput(buffer, operation) {
  try {
    return JSON.parse(buffer.toString('utf8'));
  } catch (error) {
    throw clipboardError('malformed ' + operation + ' clipboard response: ' + (error?.message ?? error));
  }
}

const darwinBackend = {
  async list() {
    const output = await runCapture('osascript', ['-l', 'JavaScript', '-', 'list'], { input: MACOS_PASTEBOARD_SCRIPT });
    return parseJsonOutput(output, 'macOS pasteboard').items ?? [];
  },
  async write(entries) {
    const payload = await writeTemporaryPayload({ entries });
    try {
      const output = await runCapture('osascript', ['-l', 'JavaScript', '-', 'write', payload.file], { input: MACOS_PASTEBOARD_SCRIPT });
      const result = parseJsonOutput(output, 'macOS pasteboard');
      if (!result.ok) {
        throw clipboardError('macOS pasteboard rejected formats: ' + (result.failed ?? []).join(', '));
      }
    } finally {
      await payload.cleanup();
    }
  },
  clear() {
    runCaptureSync('osascript', ['-l', 'JavaScript', '-', 'clear'], { input: MACOS_PASTEBOARD_SCRIPT });
  },
};

function linuxTools() {
  if (commandAvailable('wl-paste') && commandAvailable('wl-copy')) return 'wl';
  if (commandAvailable('xclip')) return 'xclip';
  return undefined;
}

function parseFormatList(output) {
  const formats = output.toString('utf8')
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter((line) => line.length > 0)
    .filter((line) => !['TARGETS', 'MULTIPLE', 'TIMESTAMP', 'SAVE_TARGETS'].includes(line));
  if (formats.length > MAX_CLIPBOARD_FORMATS) {
    throw clipboardError('clipboard advertises more than 256 formats; refusing unbounded fan-out');
  }
  return formats;
}

const linuxBackend = {
  async list(selection) {
    const tools = linuxTools();
    if (!tools) {
      throw clipboardError('no Linux clipboard tool found (install wl-clipboard or xclip)');
    }
    const listOutput = tools === 'wl'
      ? await runCapture('wl-paste', [...(selection ? ['--primary'] : []), '--list-types'])
      : await runCapture('xclip', ['-out', '-selection', selection ? 'primary' : 'clipboard', '-t', 'TARGETS']);
    const formats = parseFormatList(listOutput);
    const items = [];
    for (const format of formats) {
      try {
        const data = tools === 'wl'
          ? await runCapture('wl-paste', [...(selection ? ['--primary'] : []), '--type', format])
          : await runCapture('xclip', ['-out', '-selection', selection ? 'primary' : 'clipboard', '-t', format]);
        items.push({ format, base64: data.toString('base64') });
      } catch {
        // Clipboard ownership can change between list and read. That race is a
        // missing format in the snapshot, not a transport failure.
      }
    }
    return items;
  },
  async write(entries, selection) {
    const tools = linuxTools();
    if (!tools) {
      throw clipboardError('no Linux clipboard tool found (install wl-clipboard or xclip)');
    }
    if (entries.length > 1) {
      throw clipboardError(
        'the available Linux clipboard command-line backend cannot commit multiple MIME formats atomically',
        'ERR_ELECTRON_CLIPBOARD_ATOMIC_WRITE_UNAVAILABLE'
      );
    }
    const entry = entries[0];
    const input = Buffer.from(entry.base64, 'base64');
    if (tools === 'wl') {
      await runCapture('wl-copy', [...(selection ? ['--primary'] : []), '--type', entry.format], { input });
    } else {
      await runCapture('xclip', ['-in', '-selection', selection ? 'primary' : 'clipboard', '-t', entry.format], { input });
    }
  },
  clear(selection) {
    const tools = linuxTools();
    if (!tools) {
      throw clipboardError('no Linux clipboard tool found (install wl-clipboard or xclip)');
    }
    if (tools === 'wl') {
      // wl-copy has no portable empty-owner command across compositors; an
      // empty text payload is the closest executable clear semantic and makes
      // subsequent reads empty exactly as Electron callers observe them.
      runCaptureSync('wl-copy', [...(selection ? ['--primary'] : []), '--type', 'text/plain'], { input: Buffer.alloc(0) });
    } else {
      runCaptureSync('xclip', ['-in', '-selection', selection ? 'primary' : 'clipboard', '-t', 'text/plain'], { input: Buffer.alloc(0) });
    }
  },
};

const WINDOWS_CLIPBOARD_SCRIPT = String.raw`
Add-Type -AssemblyName System.Windows.Forms
$mode = $env:DSH_CLIPBOARD_MODE
if ($mode -eq 'clear') {
  [System.Windows.Forms.Clipboard]::Clear()
  [Console]::Out.Write('{"ok":true}')
  exit 0
}
if ($mode -eq 'list') {
  $items = @()
  $dataObject = [System.Windows.Forms.Clipboard]::GetDataObject()
  if ($null -ne $dataObject) {
    foreach ($format in $dataObject.GetFormats()) {
      $value = $dataObject.GetData($format)
      $bytes = $null
      if ($value -is [string]) { $bytes = [System.Text.Encoding]::UTF8.GetBytes($value) }
      elseif ($value -is [byte[]]) { $bytes = $value }
      elseif ($value -is [System.IO.MemoryStream]) { $bytes = $value.ToArray() }
      if ($null -ne $bytes) {
        $items += @{ format = [string]$format; base64 = [Convert]::ToBase64String($bytes) }
      }
    }
  }
  [Console]::Out.Write((ConvertTo-Json -Compress @{ items = $items }))
  exit 0
}
if ($mode -eq 'write') {
  $payload = Get-Content -LiteralPath $env:DSH_CLIPBOARD_PAYLOAD -Raw | ConvertFrom-Json
  $dataObject = New-Object System.Windows.Forms.DataObject
  foreach ($entry in $payload.entries) {
    $bytes = [Convert]::FromBase64String($entry.base64)
    $value = $bytes
    if (@('Text', 'UnicodeText', 'HTML Format', 'Rich Text Format') -contains $entry.format) {
      $value = [System.Text.Encoding]::UTF8.GetString($bytes)
    } else {
      $value = New-Object System.IO.MemoryStream(,$bytes)
    }
    $dataObject.SetData([string]$entry.format, $value)
  }
  [System.Windows.Forms.Clipboard]::SetDataObject($dataObject, $true)
  [Console]::Out.Write('{"ok":true}')
  exit 0
}
throw "unknown clipboard mode $mode"
`;

function powershellCommand() {
  return commandAvailable('powershell.exe') ? 'powershell.exe' : 'powershell';
}

function runWindowsPowerShell(mode, extraEnv = {}, input = WINDOWS_CLIPBOARD_SCRIPT) {
  return [
    powershellCommand(),
    ['-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-STA', '-Command', '-'],
    {
      input,
      env: { ...process.env, ...extraEnv, DSH_CLIPBOARD_MODE: mode },
    },
  ];
}

const win32Backend = {
  async list() {
    const [command, args, options] = runWindowsPowerShell('list');
    const output = await runCapture(command, args, { input: options.input, env: options.env });
    const parsed = parseJsonOutput(output, 'Windows clipboard');
    return Array.isArray(parsed.items) ? parsed.items : parsed.items ? [parsed.items] : [];
  },
  async write(entries) {
    const payload = await writeTemporaryPayload({ entries });
    try {
      const [command, args, options] = runWindowsPowerShell('write', { DSH_CLIPBOARD_PAYLOAD: payload.file });
      await runCapture(command, args, { input: options.input, env: options.env });
    } finally {
      await payload.cleanup();
    }
  },
  clear() {
    const [command, args, options] = runWindowsPowerShell('clear');
    const result = spawnSync(command, args, {
      input: options.input,
      env: options.env,
      timeout: CLIPBOARD_OPERATION_TIMEOUT_MS,
      maxBuffer: 1024 * 1024,
    });
    if (result.error) throw result.error;
    if (result.status !== 0) throw clipboardError('Windows clipboard clear failed');
  },
};

function backend() {
  if (process.platform === 'darwin') return darwinBackend;
  if (process.platform === 'win32') return win32Backend;
  if (process.platform === 'linux' || process.platform === 'freebsd' || process.platform === 'openbsd' || process.platform === 'netbsd') return linuxBackend;
  return {
    async list() { throw clipboardError('electron.clipboard is unsupported on platform ' + process.platform); },
    async write() { throw clipboardError('electron.clipboard is unsupported on platform ' + process.platform); },
    clear() { throw clipboardError('electron.clipboard is unsupported on platform ' + process.platform); },
  };
}

async function serializeEntries(data) {
  if (!Array.isArray(data)) throw new TypeError('clipboard.write expects an array of ClipboardItem objects');
  const entries = [];
  const seen = new Set();
  const seenFormats = new Set();
  let totalBytes = 0;
  for (const item of data) {
    if (!(item instanceof ClipboardItem)) {
      throw new TypeError('clipboard.write expects every entry to be an electron.ClipboardItem');
    }
    for (const type of item.types) {
      if (seen.has(type)) {
        throw new TypeError('clipboard.write cannot commit duplicate MIME type ' + type + ' in one operation');
      }
      seen.add(type);
      let payload = item._values.get(type);
      if (payload && typeof payload.then === 'function') payload = await payload;
      let bytes;
      if (type.toLowerCase() === BOOKMARK_TYPE) {
        bytes = Buffer.from(JSON.stringify(validateBookmark(payload, 'clipboard.write')), 'utf8');
      } else if (typeof payload === 'string') {
        bytes = Buffer.from(payload, 'utf8');
      } else if (isBlob(payload)) {
        bytes = Buffer.from(await payload.arrayBuffer());
      } else {
        throw new TypeError('clipboard.write payload for ' + type + ' did not resolve to a string or Blob');
      }
      totalBytes += bytes.length;
      if (totalBytes > MAX_CLIPBOARD_BYTES) {
        throw clipboardError('clipboard write exceeds the 64 MiB bridge safety budget');
      }
      const format = osFormatForMime(type);
      if (seenFormats.has(format)) {
        throw new TypeError('clipboard.write cannot commit duplicate OS format ' + format + ' in one operation');
      }
      seenFormats.add(format);
      entries.push({ format, mime: type, base64: bytes.toString('base64') });
    }
  }
  if (entries.length > MAX_CLIPBOARD_FORMATS) {
    throw clipboardError('clipboard write exceeds the 256-format bridge safety budget');
  }
  return entries;
}

function deserializeSnapshot(items) {
  if (items.length > MAX_CLIPBOARD_FORMATS) {
    throw clipboardError('clipboard advertises more than 256 formats; refusing unbounded fan-out');
  }
  const values = {};
  for (const item of items) {
    if (typeof item?.format !== 'string' || typeof item?.base64 !== 'string') continue;
    const mime = mimeForOsFormat(item.format);
    if (Object.prototype.hasOwnProperty.call(values, mime)) continue;
    const bytes = Buffer.from(item.base64, 'base64');
    if (mime === BOOKMARK_TYPE) {
      try {
        const bookmark = JSON.parse(bytes.toString('utf8'));
        values[mime] = validateBookmark(bookmark, 'clipboard.read');
      } catch {
        values[mime] = new Blob([bytes], { type: mime });
      }
    } else {
      values[mime] = new Blob([bytes], { type: mime });
    }
  }
  const types = Object.keys(values);
  if (types.length === 0) return [];
  return [new ClipboardItem(values)];
}

function makeClipboard(selection) {
  const api = {
    async read() {
      const items = await backend().list(selection);
      return deserializeSnapshot(items);
    },

    async write(data) {
      const entries = await serializeEntries(data);
      if (entries.length === 0) {
        api.clear();
        return;
      }
      await backend().write(entries, selection);
    },

    async readText() {
      const items = await api.read();
      for (const item of items) {
        if (!item.types.includes('text/plain')) continue;
        const blob = await item.getType('text/plain');
        return await blob.text();
      }
      return '';
    },

    async writeText(text) {
      if (typeof text !== 'string') throw new TypeError('clipboard.writeText expects a string');
      await api.write([new ClipboardItem({ 'text/plain': text })]);
    },

    async has(mimetype) {
      validateMimeType(mimetype, 'clipboard.has');
      const wantedRaw = parseRawOsFormat(mimetype);
      const snapshot = await backend().list(selection);
      if (wantedRaw !== undefined) {
        return snapshot.some((item) => item?.format === wantedRaw);
      }
      const wanted = mimetype.toLowerCase();
      return snapshot.some((item) => typeof item?.format === 'string' && mimeForOsFormat(item.format) === wanted);
    },

    clear() {
      backend().clear(selection);
    },
  };
  return api;
}

const clipboard = makeClipboard(false);
const selectionClipboard = process.platform === 'linux' ? makeClipboard(true) : undefined;
Object.defineProperty(clipboard, 'selection', {
  value: selectionClipboard,
  enumerable: true,
});

function unavailableError(name) {
  const error = new Error(
    'electron.' + name + ' is not available in the dsh plugin host process: plugins run in a ' +
    'plain Node.js runtime (oracle: Electron ELECTRON_RUN_AS_NODE mode) with no application ' +
    'lifecycle, window hierarchy, or a separate renderer process. The supported compatibility surface is ' +
    'electron.shell (openExternal/openPath/showItemInFolder/trashItem), electron.clipboard ' +
    '(read/write/readText/writeText/has/clear and ClipboardItem), and the in-worker ' +
    'electron.ipcMain/ipcRenderer channel pair.'
  );
  error.code = 'ERR_ELECTRON_UNAVAILABLE';
  return error;
}

/** Proxy that throws the fail-loud error on any use whatsoever. */
function unavailableStub(name) {
  // The target is a plain function so both the apply and construct traps are
  // reachable; arrow functions are not constructible and the proxy invariant
  // would surface a misleading TypeError instead of the fail-loud cause.
  function fail() { throw unavailableError(name); }
  return new Proxy(fail, {
    get(_target, prop) {
      // Allow inspection without exploding a mere presence probe.
      if (prop === Symbol.toPrimitive) return undefined;
      throw unavailableError(name);
    },
    set() { throw unavailableError(name); },
    apply() { throw unavailableError(name); },
    construct() { throw unavailableError(name); },
  });
}

// ---------------------------------------------------------------------------
// shell — macOS oracle-faithful operations backed by real open(1) and
// NSFileManager.trashItemAtURL. Unsupported platforms fail loud rather than
// pretending a partial opener is Electron-compatible.
// ---------------------------------------------------------------------------

const MAX_HELPER_OUTPUT_CHARS = 16 * 1024;

function unsupportedPlatform() {
  const error = new Error(
    'electron.shell is currently implemented for the macOS desktop host; ' +
    `platform ${process.platform} has no oracle-validated backend in this build`
  );
  error.code = 'ERR_ELECTRON_SHELL_UNSUPPORTED_PLATFORM';
  return error;
}

function requireMacOS() {
  if (process.platform !== 'darwin') throw unsupportedPlatform();
}

function requireString(value, name) {
  if (typeof value !== 'string') {
    throw new TypeError(`shell.${name} expects a string`);
  }
}

/**
 * Run one short-lived desktop helper and settle only when it exits. Unlike a
 * `spawn` event, waiting for exit preserves Electron's failure behavior for
 * nonexistent paths and unhandled URL schemes. stderr is retained only up to
 * MAX_HELPER_OUTPUT_CHARS, so diagnostic capture is bounded.
 */
function runHelper(command, args) {
  return new Promise((resolve, reject) => {
    let child;
    try {
      child = spawn(command, args, { stdio: ['ignore', 'ignore', 'pipe'] });
    } catch (error) {
      reject(error);
      return;
    }

    let stderr = '';
    let settled = false;
    const finish = (error) => {
      if (settled) return;
      settled = true;
      if (error) reject(error);
      else resolve({ stderr });
    };

    child.stderr.setEncoding('utf8');
    child.stderr.on('data', (chunk) => {
      const remaining = MAX_HELPER_OUTPUT_CHARS - stderr.length;
      if (remaining > 0) stderr += chunk.slice(0, remaining);
    });
    child.once('error', (error) => finish(error));
    child.once('close', (code, signal) => {
      if (code === 0) {
        finish(null);
        return;
      }
      const detail = stderr.trim();
      const error = new Error(
        detail || `${command} exited with ${signal === null ? `status ${code}` : `signal ${signal}`}`
      );
      error.code = 'ERR_ELECTRON_SHELL_HELPER';
      error.command = command;
      error.exitCode = code;
      error.signal = signal;
      error.stderr = stderr;
      finish(error);
    });
  });
}

function noApplicationForUrl(error) {
  const stderr = error && typeof error.stderr === 'string' ? error.stderr : '';
  return stderr.includes('No application knows how to open URL') || stderr.includes('Code=-10814');
}

/** Parse osascript's localized execution error back down to the NSError text. */
function osascriptFailureText(error) {
  const stderr = error && typeof error.stderr === 'string' ? error.stderr.trim() : '';
  const match = stderr.match(/execution error: (.*?) \(-?\d+\)\s*$/s);
  if (match) return match[1];
  return stderr || 'Failed to trash item';
}

// NSFileManager.trashItemAtURL:resultingItemURL:error:, invoked through the
// real macOS Objective-C AppleScript bridge. The path is passed in argv, never
// interpolated into program text. This is the same Cocoa operation Electron's
// platform_util_mac.mm calls (without Electron's delete-on-failure fallback,
// which trashItem does not use).
const TRASH_ITEM_APPLESCRIPT = `use framework "Foundation"
use scripting additions
on run argv
  set targetPath to item 1 of argv
  set fileURL to current application's NSURL's fileURLWithPath:targetPath
  set fileManager to current application's NSFileManager's defaultManager()
  set {ok, nsError} to fileManager's trashItemAtURL:fileURL resultingItemURL:(missing value) |error|:(reference)
  if ok is false then
    if nsError is missing value then error "Failed to trash item"
    error (nsError's localizedDescription() as text)
  end if
end run`;

const shell = {
  /**
   * Open an external protocol URL in the desktop's default handler. On macOS
   * `open -u` is the URL-only form of open(1); `-g` maps Electron's
   * `activate: false`. The default remains foreground activation.
   */
  async openExternal(url, options) {
    requireString(url, 'openExternal');
    requireMacOS();
    try {
      // GURL conversion rejects inputs without a syntactically valid absolute
      // URL before NSWorkspace is consulted.
      new URL(url);
    } catch {
      throw new Error('Invalid URL');
    }
    const args = [];
    if (options && options.activate === false) args.push('-g');
    args.push('-u', url);
    try {
      await runHelper('open', args);
    } catch (error) {
      throw new Error(noApplicationForUrl(error)
        ? 'No application found to open URL'
        : 'Failed to open URL');
    }
  },

  /**
   * Open a path in the desktop's default manner. Electron resolves, rather
   * than rejects, with an error string; success is exactly the empty string.
   */
  async openPath(target) {
    requireString(target, 'openPath');
    requireMacOS();
    try {
      // NSURL.fileURLWithPath resolves relative input against the process
      // working directory. Do the same before calling open(1): without this,
      // a relative string that merely looks like a URL (for example
      // `https://example.com`) would be interpreted by open(1) as a URL even
      // though Electron's file-path conversion treats it as a path. `--` keeps
      // a leading-dash path a path operand rather than an open(1) option.
      await runHelper('open', ['--', path.resolve(target)]);
      return '';
    } catch {
      return 'Failed to open path';
    }
  },

  /**
   * Reveal a path in Finder. Electron explicitly converts relative input to an
   * absolute path, invokes the platform operation synchronously, and exposes no
   * failure result, so this method intentionally remains fire-and-forget.
   */
  showItemInFolder(fullPath) {
    requireString(fullPath, 'showItemInFolder');
    requireMacOS();
    const absolute = path.isAbsolute(fullPath) ? fullPath : path.resolve(fullPath);
    runHelper('open', ['-R', '--', absolute]).catch((error) => {
      // Electron logs a platform warning but has no error return on this API.
      console.warn(`NSWorkspace failed to select file ${absolute}: ${error.message}`);
    });
  },

  /**
   * Move a path to the macOS Trash through NSFileManager. Rejection carries
   * the localized NSError text, matching Electron's promise behavior.
   */
  async trashItem(target) {
    requireString(target, 'trashItem');
    requireMacOS();
    try {
      await runHelper('osascript', ['-e', TRASH_ITEM_APPLESCRIPT, '--', target]);
    } catch (error) {
      throw new Error(osascriptFailureText(error));
    }
  },
};

// ---------------------------------------------------------------------------
// ipcMain/ipcRenderer — one explicit in-worker virtual endpoint pair. The
// channel semantics are real (structured-clone boundaries, listener and
// handler lifecycle, bounded async queues); no windows or frames are invented.
// ---------------------------------------------------------------------------

const MAX_IPC_CHANNELS = 1024;
const MAX_IPC_LISTENERS_PER_CHANNEL = 64;
const MAX_IPC_HANDLERS = 1024;
const MAX_IPC_QUEUED_DELIVERIES = 1024;
const MAX_IPC_PENDING_INVOCATIONS = 1024;

let queuedDeliveries = 0;
let pendingInvocations = 0;
const invokeHandlers = new Map();

function assertChannel(channel) {
  if (typeof channel !== 'string') {
    throw new TypeError('electron IPC channel must be a string');
  }
}

function assertListener(listener) {
  if (typeof listener !== 'function') {
    throw new TypeError('electron IPC listener must be a function');
  }
}

function checkListenerBudget(emitter, channel) {
  if (!emitter.eventNames().includes(channel) && emitter.eventNames().length >= MAX_IPC_CHANNELS) {
    throw new Error('electron IPC channel registry is full (1024 channels)');
  }
  if (emitter.listenerCount(channel) >= MAX_IPC_LISTENERS_PER_CHANNEL) {
    throw new Error('electron IPC listener limit reached for channel ' + JSON.stringify(channel) + ' (64 listeners)');
  }
}

function addListener(emitter, channel, listener, once) {
  assertChannel(channel);
  assertListener(listener);
  checkListenerBudget(emitter, channel);
  if (once) EventEmitter.prototype.once.call(emitter, channel, listener);
  else EventEmitter.prototype.on.call(emitter, channel, listener);
  return emitter;
}

function removeListener(emitter, channel, listener) {
  assertChannel(channel);
  assertListener(listener);
  EventEmitter.prototype.removeListener.call(emitter, channel, listener);
  return emitter;
}

function removeAllListeners(emitter, channel) {
  if (channel === undefined) EventEmitter.prototype.removeAllListeners.call(emitter);
  else {
    assertChannel(channel);
    EventEmitter.prototype.removeAllListeners.call(emitter, channel);
  }
  return emitter;
}

function installEmitterSurface(emitter) {
  emitter.on = (channel, listener) => addListener(emitter, channel, listener, false);
  emitter.addListener = emitter.on;
  emitter.once = (channel, listener) => addListener(emitter, channel, listener, true);
  emitter.off = (channel, listener) => removeListener(emitter, channel, listener);
  emitter.removeListener = emitter.off;
  emitter.removeAllListeners = (channel) => removeAllListeners(emitter, channel);
}

function cloneIpcValue(value) {
  // Electron serializes values across the process boundary with the
  // structured clone algorithm. Applying the same algorithm here is what
  // makes the one-process compatibility endpoint behave like the real split
  // endpoint: prototypes and identity do not leak across the channel, and
  // uncloneable values fail loudly at the send/invoke boundary.
  return structuredClone(value);
}

function cloneIpcArgs(args) {
  return structuredClone(args);
}

const ipcMain = new EventEmitter();
const ipcRenderer = new EventEmitter();
installEmitterSurface(ipcMain);
installEmitterSurface(ipcRenderer);

// There is exactly one virtual renderer endpoint in the worker. The facade is
// deliberately limited to the WebContents operations that participate in IPC;
// it is not a browser window or frame implementation.
const virtualWebContents = {
  id: 1,
  isDestroyed() {
    return false;
  },
  send(channel, ...args) {
    deliverToRenderer(channel, args);
  },
};

function makeRendererEvent() {
  return {
    frameId: 1,
    processId: process.pid,
    ports: [],
  };
}

function makeMainEvent() {
  return {
    frameId: 1,
    processId: process.pid,
    sender: virtualWebContents,
    // A plugin worker has no browser frame to represent. Null is truthful
    // here; unlike a real Electron WebFrameMain, no URL or frame tree is
    // fabricated for security decisions.
    senderFrame: null,
    ports: [],
    returnValue: undefined,
    reply(channel, ...args) {
      deliverToRenderer(channel, args);
    },
  };
}

function makeInvokeEvent() {
  return {
    frameId: 1,
    processId: process.pid,
    sender: virtualWebContents,
    senderFrame: null,
    ports: [],
  };
}

function enqueueDelivery(emitter, channel, event, args) {
  if (queuedDeliveries >= MAX_IPC_QUEUED_DELIVERIES) {
    throw new Error('electron IPC delivery queue is full (1024 queued messages); wait for queued sends to drain');
  }
  queuedDeliveries += 1;
  setImmediate(() => {
    queuedDeliveries -= 1;
    emitter.emit(channel, event, ...args);
  });
}

function deliverToMain(channel, args, synchronous) {
  assertChannel(channel);
  const clonedArgs = cloneIpcArgs(args);
  const event = makeMainEvent();
  if (synchronous) {
    ipcMain.emit(channel, event, ...clonedArgs);
    return cloneIpcValue(event.returnValue);
  }
  enqueueDelivery(ipcMain, channel, event, clonedArgs);
  return undefined;
}

function deliverToRenderer(channel, args) {
  assertChannel(channel);
  const clonedArgs = cloneIpcArgs(args);
  enqueueDelivery(ipcRenderer, channel, makeRendererEvent(), clonedArgs);
}

function validateHandleRegistration(channel, listener) {
  assertChannel(channel);
  assertListener(listener);
  if (invokeHandlers.has(channel)) {
    throw new Error("Attempted to register a second handler for '" + channel + "'");
  }
  if (invokeHandlers.size >= MAX_IPC_HANDLERS) {
    throw new Error('electron IPC handler registry is full (1024 handlers)');
  }
}

Object.assign(ipcMain, {
  handle(channel, listener) {
    validateHandleRegistration(channel, listener);
    invokeHandlers.set(channel, listener);
  },

  handleOnce(channel, listener) {
    validateHandleRegistration(channel, listener);
    const onceHandler = function (...args) {
      if (invokeHandlers.get(channel) === onceHandler) invokeHandlers.delete(channel);
      return listener(...args);
    };
    invokeHandlers.set(channel, onceHandler);
  },

  removeHandler(channel) {
    assertChannel(channel);
    invokeHandlers.delete(channel);
  },
});

Object.assign(ipcRenderer, {
  send(channel, ...args) {
    deliverToMain(channel, args, false);
  },

  sendSync(channel, ...args) {
    return deliverToMain(channel, args, true);
  },

  invoke(channel, ...args) {
    try {
      assertChannel(channel);
    } catch (error) {
      return Promise.reject(error);
    }
    let clonedArgs;
    try {
      clonedArgs = cloneIpcArgs(args);
    } catch (error) {
      return Promise.reject(error);
    }
    if (pendingInvocations >= MAX_IPC_PENDING_INVOCATIONS) {
      return Promise.reject(new Error('electron IPC invoke backlog is full (1024 pending invocations)'));
    }
    const listener = invokeHandlers.get(channel);
    if (listener === undefined) {
      return Promise.reject(new Error("No handler registered for '" + channel + "'"));
    }
    pendingInvocations += 1;
    return Promise.resolve()
      .then(() => listener(makeInvokeEvent(), ...clonedArgs))
      .then((value) => cloneIpcValue(value))
      .finally(() => {
        pendingInvocations -= 1;
      });
  },
});

// ---------------------------------------------------------------------------
// Module surface. Real implementations for shell/clipboard; fail-loud stubs
// for every other documented Electron main-process export. Unknown names stay
// undefined, exactly like the real module. Each export is a named binding so
// cjs-module-lexer can project them into ESM named imports.
// ---------------------------------------------------------------------------

const app = unavailableStub('app');
const autoUpdater = unavailableStub('autoUpdater');
const BaseWindow = unavailableStub('BaseWindow');
const BrowserView = unavailableStub('BrowserView');
const BrowserWindow = unavailableStub('BrowserWindow');
const contentTracing = unavailableStub('contentTracing');
const contextBridge = unavailableStub('contextBridge');
const crashReporter = unavailableStub('crashReporter');
const desktopCapturer = unavailableStub('desktopCapturer');
const dialog = unavailableStub('dialog');
const globalShortcut = unavailableStub('globalShortcut');
const inAppPurchase = unavailableStub('inAppPurchase');
const Menu = unavailableStub('Menu');
const MenuItem = unavailableStub('MenuItem');
const MessageChannelMain = unavailableStub('MessageChannelMain');
const nativeImage = unavailableStub('nativeImage');
const nativeTheme = unavailableStub('nativeTheme');
const net = unavailableStub('net');
const netLog = unavailableStub('netLog');
const Notification = unavailableStub('Notification');
// Absent: plugins look for it to use it where there is one, and rc.4's plugin
// process has none.
const powerMonitor = undefined;
const powerSaveBlocker = unavailableStub('powerSaveBlocker');
const protocol = unavailableStub('protocol');
const pushNotifications = unavailableStub('pushNotifications');
const safeStorage = unavailableStub('safeStorage');
const screen = unavailableStub('screen');
const session = unavailableStub('session');
const systemPreferences = unavailableStub('systemPreferences');
const TouchBar = unavailableStub('TouchBar');
const Tray = unavailableStub('Tray');
const utilityProcess = unavailableStub('utilityProcess');
const webContents = unavailableStub('webContents');
const webFrame = unavailableStub('webFrame');
const webFrameMain = unavailableStub('webFrameMain');
const WebContentsView = unavailableStub('WebContentsView');

module.exports = {
  shell,
  clipboard,
  ClipboardItem,
  app,
  autoUpdater,
  BaseWindow,
  BrowserView,
  BrowserWindow,
  contentTracing,
  contextBridge,
  crashReporter,
  desktopCapturer,
  dialog,
  globalShortcut,
  inAppPurchase,
  ipcMain,
  ipcRenderer,
  Menu,
  MenuItem,
  MessageChannelMain,
  nativeImage,
  nativeTheme,
  net,
  netLog,
  Notification,
  powerMonitor,
  powerSaveBlocker,
  protocol,
  pushNotifications,
  safeStorage,
  screen,
  session,
  systemPreferences,
  TouchBar,
  Tray,
  utilityProcess,
  webContents,
  webFrame,
  webFrameMain,
  WebContentsView,
};
