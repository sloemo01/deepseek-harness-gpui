/**
 * The registration queue the original index installs as an inline head script
 * (`window.__ModuleLoader__` in queue mode). Bundles evaluated before the
 * module system exists push their registrations here; `gpui-bridge.ts`
 * imports this module first so the queue exists before any of them runs.
 * @module apps/web/src/gpui-bridge-queue
 */

/** One queued bundle registration. */
export interface QueuedRegistration { id: string; factory: unknown }

/** The queue-mode facade the module system adopts as its registration target. */
export const registrationQueue = {
  mode: 'queue' as string,
  pendingQueue: [] as QueuedRegistration[],
  load(registration: QueuedRegistration): void { this.pendingQueue.push(registration) },
}

;(globalThis as { __ModuleLoader__?: unknown }).__ModuleLoader__ = registrationQueue
