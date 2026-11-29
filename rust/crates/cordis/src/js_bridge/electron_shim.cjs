'use strict';
/**
 * Electron main-process compatibility surface for plugins running in the dsh
 * Node.js plugin host.
 *
 * Oracle facts (ts-oracle): the desktop application spawns its plugin host as
 * the Electron binary in ELECTRON_RUN_AS_NODE mode (`apps/desktop/src/
 * host-process.ts`, `node-environment.ts`). In that mode the process is a
 * plain Node.js runtime: `require('electron')` does not resolve to any
 * application surface and no BrowserWindow/ipcMain/app lifecycle exists. The
 * oracle therefore exposes *no* Electron module surface to plugin code, and no
 * audited dsh-plugin.org registry plugin (20/20) imports `electron` directly;
 * they only feature-detect `process.versions.electron` to propagate
 * ELECTRON_RUN_AS_NODE into their own grandchildren.
 *
 * This shim exists so electron-importing plugins can still run where a real
 * implementation is meaningful in a headless plugin host:
 *
 *   - `shell.openExternal` / `openPath` / `showItemInFolder` / `trashItem`
 *     are backed by the real OS opener/trash facilities;
 *   - `clipboard.readText` / `writeText` / `clear` are backed by the real
 *     platform clipboard tools;
 *   - every other documented electron export is present but fail-loud: any
 *     use throws a named error instead of silently degrading, matching the
 *     oracle's load-time failure mode as closely as a provided surface can.
 *
 * `process.versions.electron` is deliberately left undefined: the worker is a
 * genuine Node.js binary, so plugin feature detection correctly concludes
 * that grandchildren must not propagate ELECTRON_RUN_AS_NODE.
 */

const { spawn, spawnSync } = require('node:child_process');
const path = require('node:path');

function unavailableError(name) {
  const error = new Error(
    'electron.' + name + ' is not available in the dsh plugin host process: plugins run in a ' +
    'plain Node.js runtime (oracle: Electron ELECTRON_RUN_AS_NODE mode) with no application ' +
    'lifecycle, window hierarchy, or renderer IPC. The supported compatibility surface is ' +
    'electron.shell (openExternal/openPath/showItemInFolder/trashItem) and electron.clipboard ' +
    '(readText/writeText/clear).'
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
// shell — backed by the real OS open/trash facilities.
// ---------------------------------------------------------------------------

function platformOpener() {
  if (process.platform === 'darwin') return { command: 'open', args: (target) => [target] };
  if (process.platform === 'win32') {
    return { command: 'rundll32', args: (target) => ['url.dll,FileProtocolHandler', target] };
  }
  return { command: 'xdg-open', args: (target) => [target] };
}

function openDetached(command, args) {
  return new Promise((resolve, reject) => {
    let child;
    try {
      child = spawn(command, args, { detached: true, stdio: 'ignore' });
    } catch (error) {
      reject(error);
      return;
    }
    child.once('error', reject);
    child.once('spawn', () => {
      child.unref();
      resolve();
    });
  });
}

function commandAvailable(command) {
  const probe = process.platform === 'win32' ? 'where' : 'command';
  try {
    if (process.platform === 'win32') {
      return spawnSync(probe, [command], { stdio: 'ignore' }).status === 0;
    }
    return spawnSync('sh', ['-c', 'command -v "$1" >/dev/null 2>&1', 'sh', command], { stdio: 'ignore' }).status === 0;
  } catch {
    return false;
  }
}

const shell = {
  /**
   * Open a URL with the system default handler. Resolves once the OS opener
   * accepted the request, mirroring Electron's promise contract.
   */
  async openExternal(url, _options) {
    if (typeof url !== 'string' || url.length === 0) {
      throw new TypeError('shell.openExternal expects a non-empty URL string');
    }
    const opener = platformOpener();
    await openDetached(opener.command, opener.args(url));
  },

  /** Open a path with its default application. Resolves to Electron's
   * error-string contract: empty on success, a diagnostic otherwise. */
  async openPath(target) {
    if (typeof target !== 'string' || target.length === 0) {
      throw new TypeError('shell.openPath expects a non-empty path string');
    }
    const opener = platformOpener();
    try {
      await openDetached(opener.command, opener.args(target));
      return '';
    } catch (error) {
      return 'failed to open path: ' + (error && error.message ? error.message : String(error));
    }
  },

  /** Reveal a file in the system file manager. Best-effort per platform:
   * macOS/Windows select the item; Linux opens the containing folder because
   * xdg-open cannot select. */
  showItemInFolder(fullPath) {
    if (typeof fullPath !== 'string' || fullPath.length === 0) {
      throw new TypeError('shell.showItemInFolder expects a non-empty path string');
    }
    if (process.platform === 'darwin') {
      void openDetached('open', ['-R', fullPath]).catch(() => undefined);
    } else if (process.platform === 'win32') {
      void openDetached('explorer.exe', ['/select,' + fullPath]).catch(() => undefined);
    } else {
      void openDetached('xdg-open', [path.dirname(fullPath)]).catch(() => undefined);
    }
  },

  /** Move a path to the OS trash. Fails loud where no trash facility exists. */
  async trashItem(target) {
    if (typeof target !== 'string' || target.length === 0) {
      throw new TypeError('shell.trashItem expects a non-empty path string');
    }
    if (process.platform === 'darwin') {
      const script = 'tell application "Finder" to delete POSIX file ' + JSON.stringify(target);
      await openDetached('osascript', ['-e', script]);
      return;
    }
    if (process.platform === 'linux') {
      if (commandAvailable('gio')) {
        await openDetached('gio', ['trash', target]);
        return;
      }
      if (commandAvailable('trash-put')) {
        await openDetached('trash-put', [target]);
        return;
      }
    }
    throw unavailableError('shell.trashItem (no OS trash facility on this platform)');
  },
};

// ---------------------------------------------------------------------------
// clipboard — backed by the real platform clipboard tools. Electron's
// clipboard API is synchronous, so these use spawnSync exactly like the
// oracle-side shell-outs in audited registry plugins.
// ---------------------------------------------------------------------------

let clipboardBackend;

function detectClipboardBackend() {
  if (clipboardBackend !== undefined) return clipboardBackend;
  clipboardBackend = null;
  if (process.platform === 'darwin') {
    clipboardBackend = {
      read: (selection) => ({ command: 'pbpaste', args: selection ? ['-Prefer', 'txt'] : [] }),
      write: () => ({ command: 'pbcopy', args: [] }),
    };
    return clipboardBackend;
  }
  if (process.platform === 'win32') {
    clipboardBackend = {
      read: () => ({
        command: 'powershell.exe',
        args: ['-NoProfile', '-NonInteractive', '-Command', '[Console]::Out.Write((Get-Clipboard -Raw) -replace "\\r\\n$","")'],
      }),
      write: () => ({
        command: 'powershell.exe',
        args: ['-NoProfile', '-NonInteractive', '-Command', 'Set-Clipboard -Value ([Console]::In.ReadToEnd())'],
      }),
    };
    return clipboardBackend;
  }
  // linux/bsd: prefer wayland, then X11 tools.
  if (commandAvailable('wl-paste') && commandAvailable('wl-copy')) {
    clipboardBackend = {
      read: (selection) => ({ command: 'wl-paste', args: selection ? ['--primary', '--no-newline'] : ['--no-newline'] }),
      write: (selection) => ({ command: 'wl-copy', args: selection ? ['--primary'] : [] }),
    };
  } else if (commandAvailable('xclip')) {
    clipboardBackend = {
      read: (selection) => ({ command: 'xclip', args: ['-out', '-selection', selection ? 'primary' : 'clipboard'] }),
      write: (selection) => ({ command: 'xclip', args: ['-in', '-selection', selection ? 'primary' : 'clipboard'] }),
    };
  } else if (commandAvailable('xsel')) {
    clipboardBackend = {
      read: (selection) => ({ command: 'xsel', args: selection ? ['--primary', '--output'] : ['--clipboard', '--output'] }),
      write: (selection) => ({ command: 'xsel', args: selection ? ['--primary', '--input'] : ['--clipboard', '--input'] }),
    };
  }
  return clipboardBackend;
}

function requireClipboardBackend() {
  const backend = detectClipboardBackend();
  if (!backend) {
    throw unavailableError('clipboard (no platform clipboard tool: install pbcopy/pbpaste, wl-clipboard, xclip, or xsel)');
  }
  return backend;
}

const clipboard = {
  readText(type) {
    const backend = requireClipboardBackend();
    const spec = backend.read(type === 'selection');
    const result = spawnSync(spec.command, spec.args, { encoding: 'utf8', maxBuffer: 64 * 1024 * 1024 });
    if (result.error) throw result.error;
    return typeof result.stdout === 'string' ? result.stdout : '';
  },
  writeText(text, type) {
    if (typeof text !== 'string') {
      throw new TypeError('clipboard.writeText expects a string');
    }
    const backend = requireClipboardBackend();
    const spec = backend.write(type === 'selection');
    const result = spawnSync(spec.command, spec.args, { input: text, encoding: 'utf8' });
    if (result.error) throw result.error;
    if (result.status !== 0) {
      throw new Error('clipboard write failed: ' + (result.stderr || spec.command + ' exited ' + result.status));
    }
  },
  clear(type) {
    clipboard.writeText('', type);
  },
};

// ---------------------------------------------------------------------------
// Module surface. Real implementations for shell/clipboard; fail-loud stubs
// for every other documented Electron main-process export. Unknown names stay
// undefined, exactly like the real module. Each export is a named binding so
// the final shorthand object literal is statically detectable by
// cjs-module-lexer and ESM `import { shell } from 'electron'` resolves.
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
const ipcMain = unavailableStub('ipcMain');
const ipcRenderer = unavailableStub('ipcRenderer');
const Menu = unavailableStub('Menu');
const MenuItem = unavailableStub('MenuItem');
const MessageChannelMain = unavailableStub('MessageChannelMain');
const nativeImage = unavailableStub('nativeImage');
const nativeTheme = unavailableStub('nativeTheme');
const net = unavailableStub('net');
const netLog = unavailableStub('netLog');
const Notification = unavailableStub('Notification');
const powerMonitor = unavailableStub('powerMonitor');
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
