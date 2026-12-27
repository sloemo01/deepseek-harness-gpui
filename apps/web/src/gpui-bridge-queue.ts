/**
 * The registration queue the original index installs as an inline head script
 * (`window.__ModuleLoader__` in queue mode). Bundles evaluated before the
 * module system exists push their registrations here; `gpui-bridge.ts`
 * imports this module first so the queue exists before any of them runs.
 * @module apps/web/src/gpui-bridge-queue
 */

import type { ClientModuleLoaderTarget } from '@deepseek-ai/dsh-client-modules/client'

/** The queue-mode facade the module system adopts as its registration target. */
export const registrationQueue: ClientModuleLoaderTarget = {
  mode: 'queue',
  pendingQueue: [],
  load(registration) { this.pendingQueue.push(registration) },
  create() { throw new Error('plugin bridge: gpui-bridge.ts creates the module system') },
}

;(globalThis as { __ModuleLoader__?: unknown }).__ModuleLoader__ = registrationQueue
