'use strict';
/**
 * Electron `shell` compatibility surface for plugins running in the dsh
 * Node.js plugin host.
 *
 * The oracle desktop uses Electron's real `shell` implementation only in its
 * main process; its plugin host is a plain Node runtime. This module implements
 * the meaningful headless subset with the same externally visible contracts:
 *
 *   - openExternal resolves/rejects and honors macOS `activate` semantics;
 *   - openPath resolves to Electron's error-string contract;
 *   - showItemInFolder is fire-and-forget and resolves relative paths first;
 *   - trashItem uses the same NSFileManager trash operation as Electron.
 *
 * The implementation is deliberately macOS-backed in this lane: URLs and paths
 * go through the real `/usr/bin/open` behavior (spawned without a shell), and
 * trashing goes through osascript's direct NSFileManager.trashItemAtURL bridge.
 * No request text is concatenated into a shell or AppleScript program. Child
 * stderr capture is bounded so a malfunctioning helper cannot grow worker
 * memory without limit.
 */

const { spawn } = require('node:child_process');
const path = require('node:path');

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

module.exports = { shell };
