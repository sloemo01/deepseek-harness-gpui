'use strict';
/**
 * Electron IPC compatibility surface for plugins running in the dsh Node.js
 * bridge worker.
 *
 * Oracle audit (ts-oracle): the desktop application spawns its plugin host as
 * the Electron executable with ELECTRON_RUN_AS_NODE=1
 * (`apps/desktop/src/host-process.ts`, `node-environment.ts`). That host is a
 * plain Node.js runtime: no real BrowserWindow, WebContents, application
 * lifecycle, or desktop renderer exists for plugin code. The oracle's real
 * ipcMain/ipcRenderer use is confined to the desktop shell and its preloads.
 *
 * This module therefore implements the channel semantics that are meaningful
 * inside the bridge — `send`/`sendSync` delivery, `invoke`/`handle`
 * request-response, `on`/`once`/`off` listener management, and `event.reply`
 * — against one explicit in-worker virtual endpoint pair. It does not invent
 * windows, frames, or application ownership. Arguments and results use
 * structured-clone semantics, matching Electron's cross-process data contract
 * rather than accidentally sharing mutable object identity inside this one
 * process.
 *
 * Memory decisions: listener/handler registries are bounded at rates far
 * above legitimate plugin use and have the same process lifetime as Electron's
 * real global IPC objects. Asynchronous delivery uses the Node event queue;
 * because `send` is fire-and-forget and cannot exert backpressure, the shim
 * fails loudly once 1024 deliveries are still queued rather than letting a
 * hostile loop grow native memory without bound. Invoke calls are naturally
 * caller-owned promises and are likewise capped at 1024 unresolved calls.
 */

const { EventEmitter } = require('node:events');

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

// Named exports must remain statically analyzable by cjs-module-lexer so both
// `const { ipcMain } = require('electron')` and
// `import { ipcMain } from 'electron'` observe the same singleton objects.
module.exports = {
  ipcMain,
  ipcRenderer,
};
