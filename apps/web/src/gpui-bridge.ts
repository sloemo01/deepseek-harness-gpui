/**
 * Plugin client runtime for the GPUI web client. The GPUI page draws its own
 * interface on a canvas under a strict script policy, so it frames this entry
 * (`gpui/plugin-runtime.html`) to run the `dsh.client` halves of installed
 * plugins with the same module system, Cordis loader, shared modules, and Host
 * RPC as the original Web client. The original interface mounts into a hidden
 * container so every client service and slot a plugin injects exists; the one
 * surface the GPUI client shows renders through a portal that fills the frame,
 * and the GPUI client places the frame over the rectangle it reserved.
 *
 * Frame face: `window.__dshPluginBridge` (see {@link PluginBridge}).
 * @module apps/web/src/gpui-bridge
 */
import { registrationQueue } from './gpui-bridge-queue.ts'
// The Web client's base styles and brand font, as `main.ts` and `boot.ts` load them.
import '@deepseek-ai/dsh-client-ui-theme/brand-font.css'
import '@deepseek-ai/dsh-client-web/src/base.css'
import { createElement, useSyncExternalStore } from 'react'
import type { ReactNode } from 'react'
import { createPortal } from 'react-dom'
import { Context } from '@deepseek-ai/cordis'
import type {} from '@deepseek-ai/dsh-client-ui-renderer/client'
import * as modulesClient from '@deepseek-ai/dsh-client-modules/client'
import type { ClientModuleLoaderTarget, WebBootGraph } from '@deepseek-ai/dsh-client-modules/client'
import { bootClient } from '@deepseek-ai/dsh-client-web/src/boot-client.ts'
import { mountClient } from '@deepseek-ai/dsh-client-web/src/mount.ts'
import { getStaticModules } from '@deepseek-ai/dsh-client-web/src/seed.ts'
import { BRIDGE_REGISTRANT, MAPPED_SLOTS, SurfaceHost, mirrorChildren } from './gpui-bridge-surfaces.ts'
import type { CallbackCall, MappedSlot, SharedSeat, SlotRow, SurfaceContent as FrameContent, UnhostedRow } from './gpui-bridge-surfaces.ts'

const { createClientModuleSystem, stripClientSuffix } = modulesClient

/** Package id of the module system; the Host's bootstrap batch row. */
const CLIENT_MODULES_ID = '@deepseek-ai/dsh-client-modules'
/** Host route serving the composed client graph (`CLIENT_BOOT_ROUTE` in app-boot). */
const CLIENT_BOOT_PATH = '/plugins-boot.json'
/** Private mirror of `settings.section` for compositions whose settings shell owns that slot directly. */
const SETTINGS_MIRROR_SLOT = 'gpui.bridge.settings.section'

interface HitRect { x: number; y: number; width: number; height: number }

interface NativeBridge {
  postMessage(message: string): void
}

function nativeBridge(): NativeBridge | undefined {
  return (globalThis as { webkit?: { messageHandlers?: { dshBridge?: NativeBridge } } }).webkit?.messageHandlers?.dshBridge
}

function postNative(row: object): void {
  nativeBridge()?.postMessage(JSON.stringify(row))
}

/**
 * Full Web client mode: enabled plugins rewrite so much of the Web shell that
 * the runtime boots the genuine client visibly and takes the window's input,
 * instead of the slim anchor behind native GPUI.
 */
const FULL_CLIENT = new URLSearchParams(window.location.search).get('client') === 'full'
/**
 * The full client has mounted. Until then it claims no input, so a boot that
 * fails leaves the native shell beneath fully usable.
 */
let fullClientMounted = false

/**
 * Height of the window's top strip in full client mode. The client's darwin
 * frame keeps it clear for the traffic lights; outside its controls the strip
 * stays with the native window so it drags as a title bar.
 */
function titleStripHeight(): number {
  const value = Number.parseFloat(getComputedStyle(document.documentElement).getPropertyValue('--dsh-frame-top-clearance'))
  return Number.isFinite(value) && value > 0 ? value : 48
}

function fullClientHitRects(): HitRect[] {
  if (!fullClientMounted) return []
  const strip = Math.min(titleStripHeight(), window.innerHeight)
  const rects: HitRect[] = [{ x: 0, y: strip, width: window.innerWidth, height: window.innerHeight - strip }]
  for (const element of document.querySelectorAll(INTERACTIVE_SELECTOR)) {
    const rect = element.getBoundingClientRect()
    if (rect.top >= strip || rect.bottom <= 0 || rect.width < 1 || rect.height < 1) continue
    if (rects.length < 256) rects.push({ x: rect.x, y: rect.y, width: rect.width, height: Math.min(rect.bottom, strip) - rect.y })
  }
  return rects
}

const INTERNAL_OVERLAY_IDS = new Set(['root', 'dsh-plugin-host', 'dsh-plugin-surface', 'dsh-plugin-titles', 'dsh-composer-anchors'])
const INTERACTIVE_SELECTOR = 'a,button,input,select,textarea,summary,[contenteditable="true"],[tabindex],[role="button"],[role="link"],[role="menuitem"],[role="option"],[role="switch"],[role="tab"],[role="checkbox"],[role="radio"],[role="slider"],[role="combobox"],[role="textbox"]'
const ADDITIVE_ATTRIBUTE = 'data-gpui-additive'
const ADDITIVE_SELECTOR = '[class*="dsh-"],[id*="dsh-"],[data-dsh],[data-plugin],[data-plugin-css],[class*="holo"],[id*="holo"],[data-holo],[class*="whale"],[id*="whale"],[data-whale]'

function overlayHitRects(): HitRect[] {
  if (FULL_CLIENT) return fullClientHitRects()
  const view = document.defaultView
  if (view === null) return []
  const rects: HitRect[] = []
  const push = (rect: DOMRect): void => {
    if (rects.length < 256) rects.push({ x: rect.x, y: rect.y, width: rect.width, height: rect.height })
  }
  const walk = (element: Element, depth: number): void => {
    const style = view.getComputedStyle(element)
    if (style.display === 'none' || style.visibility !== 'visible' || style.opacity === '0') return
    const rect = element.getBoundingClientRect()
    if (rect.width >= 1 && rect.height >= 1 && style.pointerEvents !== 'none') {
      const positioned = style.position === 'fixed' || style.position === 'absolute'
      if ((element.parentElement === document.body && !element.classList.contains('dsh-plugin-shared-surface')) || positioned || element.matches(INTERACTIVE_SELECTOR)) push(rect)
    }
    if (depth < 8) for (const child of element.children) walk(child, depth + 1)
  }
  for (const child of document.body.children) {
    if (child.id === 'root') {
      for (const additive of child.querySelectorAll(`[${ADDITIVE_ATTRIBUTE}]`)) walk(additive, 0)
      continue
    }
    if (INTERNAL_OVERLAY_IDS.has(child.id)) continue
    if (child.classList.contains('dsh-plugin-shared-surface') && child.getAttribute('data-plugin-hit') === 'seat') {
      const style = view.getComputedStyle(child)
      const rect = child.getBoundingClientRect()
      if (style.display !== 'none' && style.visibility === 'visible' && style.opacity !== '0'
        && style.pointerEvents !== 'none' && rect.width >= 1 && rect.height >= 1) push(rect)
      continue
    }
    const name = child.nodeName.toLowerCase()
    if (name === 'script' || name === 'style' || name === 'link' || name === 'svg') continue
    walk(child, 0)
  }
  return rects
}

/**
 * Page paint the runtime document must never show: GPUI is the page, so the
 * root elements stay transparent whatever a plugin's stylesheet says. Inline
 * `!important` outranks every author rule (skins such as claude-style paint
 * `body[data-…]` with more specific selectors than any plain override).
 */
const ROOT_PAINT = { 'background-color': 'transparent', 'background-image': 'none' } as const
/** Dataset key holding a plugin's own inline root paint, for the theme reader. */
const ROOT_PAINT_STASH = 'gpuiRootPaint'

function holdRootPaint(element: HTMLElement): void {
  const stash = JSON.parse(element.dataset[ROOT_PAINT_STASH] ?? '{}') as Record<string, [string, string]>
  let changed = false
  for (const [property, held] of Object.entries(ROOT_PAINT)) {
    const value = element.style.getPropertyValue(property)
    const priority = element.style.getPropertyPriority(property)
    if (value === held && priority === 'important') continue
    if (value === '') delete stash[property]
    else stash[property] = [value, priority]
    element.style.setProperty(property, held, 'important')
    changed = true
  }
  if (changed) element.dataset[ROOT_PAINT_STASH] = JSON.stringify(stash)
}

function installRootPaintHold(): void {
  const hold = (): void => {
    holdRootPaint(document.documentElement)
    holdRootPaint(document.body)
  }
  hold()
  const observer = new MutationObserver(hold)
  for (const root of [document.documentElement, document.body]) {
    observer.observe(root, { attributes: true, attributeFilter: ['style'] })
  }
}

function installOverlayHitPush(): void {
  const transparent = document.createElement('style')
  transparent.textContent = 'html, html body { overflow: hidden; }'
  document.head.append(transparent)
  // The full Web client is the page: its own root paint (a skin's page
  // background) shows, as in the Web client.
  if (!FULL_CLIENT) installRootPaintHold()
  let scheduled = false
  let last = ''
  const publish = (): void => {
    scheduled = false
    const rects = overlayHitRects()
    const payload = JSON.stringify(rects)
    if (payload === last) return
    last = payload
    postNative({ kind: 'hitRegions', rects })
  }
  const schedule = (): void => {
    if (scheduled) return
    scheduled = true
    requestAnimationFrame(publish)
  }
  const observer = new MutationObserver(() => {
    schedule()
    publishThemeDirty()
  })
  observer.observe(document.body, {
    childList: true,
    subtree: true,
    attributes: true,
    attributeFilter: ['class', 'style', 'hidden', 'inert'],
  })
  window.addEventListener('resize', schedule)
  publish()
}

function insideMappedSlot(element: Element): boolean {
  const seat = element.closest('[data-slot]')?.getAttribute('data-slot')
  return seat !== undefined && seat !== null && seat in MAPPED_SLOTS
}

function markAdditive(root: ParentNode): void {
  const mark = (element: Element): void => {
    if (element.matches(ADDITIVE_SELECTOR) && !insideMappedSlot(element)) element.setAttribute(ADDITIVE_ATTRIBUTE, '')
  }
  if (root instanceof Element) mark(root)
  for (const element of root.querySelectorAll(ADDITIVE_SELECTOR)) mark(element)
}

/**
 * Keeps the Oracle tree present but invisible while additive plugin nodes stay
 * in their original DOM positions. `visibility` is inherited but may be
 * re-enabled per descendant, so this preserves each node's layout context,
 * listeners, canvas state, shadow roots, and mutation-observer relationships.
 */
function installGhostHost(host: HTMLElement): void {
  host.classList.add('dsh-native-host-ghost')
  const style = document.createElement('style')
  style.textContent = `
.dsh-native-host-ghost [${ADDITIVE_ATTRIBUTE}] { visibility: visible !important; }
.dsh-native-host-ghost [${ADDITIVE_ATTRIBUTE}]:where(${INTERACTIVE_SELECTOR}),
.dsh-native-host-ghost [${ADDITIVE_ATTRIBUTE}] :where(${INTERACTIVE_SELECTOR}) { pointer-events: auto !important; }
`
  document.head.append(style)
  const observer = new MutationObserver((records) => {
    for (const record of records) {
      if (record.type === 'attributes' && record.target instanceof Element && record.target.matches(ADDITIVE_SELECTOR) && !insideMappedSlot(record.target)) {
        record.target.setAttribute(ADDITIVE_ATTRIBUTE, '')
      }
      for (const node of record.addedNodes) {
        if (node instanceof Element) markAdditive(node)
      }
    }
  })
  observer.observe(host, {
    childList: true,
    subtree: true,
    attributes: true,
    attributeFilter: ['class', 'id', 'data-dsh', 'data-holo', 'data-whale'],
  })
  markAdditive(host)
}

function publishCatalog(): void {
  if (ctx.get('slots') === undefined) return
  postNative({ kind: 'catalog', rows: surfaces.catalog() })
}

let themeDirtyTimer: number | undefined
function publishThemeDirty(): void {
  if (themeDirtyTimer !== undefined) window.clearTimeout(themeDirtyTimer)
  themeDirtyTimer = window.setTimeout(() => {
    themeDirtyTimer = undefined
    postNative({ kind: 'themeDirty' })
  }, 120)
}

/** What the frame shows. */
interface SurfaceContent { kind: 'settings.section'; id: string }

/** One plugin settings section, as listed in Settings navigation. */
interface SectionRow { id: string; label: string; order: number }

/** The frame face the GPUI client calls through `window.__dshPluginBridge`. */
interface PluginBridge {
  /** Resolves once the plugin tree is active; rejects with the boot failure. */
  ready: Promise<void>
  /** Plugin-registered settings sections in navigation order. */
  sections(): SectionRow[]
  /** Calls `listener` whenever {@link sections} may have changed; returns the unsubscribe. */
  subscribe(listener: () => void): () => void
  /** Show `content` filling the frame, replacing what it showed. */
  show(content: SurfaceContent): void
  /** Show nothing. */
  clear(): void
  /** Third-party registrations of the slots GPUI hosts. */
  catalog(): SlotRow[]
  /** Third-party registrations of the declared slots GPUI does not host, with the reason. */
  unhosted(): UnhostedRow[]
  /** Show `content` in the GPUI frame `[data-plugin-surface="id"]`; false until that frame has loaded. */
  attach(id: string, content: FrameContent): boolean
  /** Show `content` at GPUI's window-relative seat inside this shared runtime document. */
  attachShared(id: string, content: FrameContent, seat: SharedSeat): boolean
  /** Stop showing anything in frame `id`. */
  detach(id: string): void
  /** Content size and painted rectangles of frame `id`. */
  measure(id: string): ReturnType<SurfaceHost['measure']>
  /** Show `content` in this document itself; used by standalone native surface web views. */
  attachSelf(content: FrameContent): boolean
  /** Content size and painted rectangles of this document's own surface. */
  measureSelf(): ReturnType<SurfaceHost['measure']>
  /** Session whose scope session-scoped plugin entries render in. */
  setSession(id: string | undefined): void
  /** Owner callbacks plugin entries called since the last take; GPUI handles each by its issued name. */
  takeCallbacks(): CallbackCall[]
}

let shown: SurfaceContent | undefined
let shownVersion = 0
const shownListeners = new Set<() => void>()
const sectionListeners = new Set<() => void>()

function setShown(content: SurfaceContent | undefined): void {
  if (shown?.kind === content?.kind && shown?.id === content?.id) return
  shown = content
  shownVersion++
  for (const listener of shownListeners) listener()
}

/** Element the shown surface renders into; fills the frame. */
function surfaceElement(): HTMLElement {
  let element = document.getElementById('dsh-plugin-surface')
  if (element === null) {
    element = document.createElement('div')
    element.id = 'dsh-plugin-surface'
    element.style.cssText = 'position:fixed;inset:0;overflow:auto'
    document.body.append(element)
  }
  return element
}

/** Props the slot renderer injects into a registered entry component. */
interface OutletProps {
  renderFactorySlot: (name: string, props: object) => ReactNode
  renderSlot: (key: string, owner: object, opts?: object) => ReactNode
  renderSlotChain: (key: string, owner: object, opts?: object) => ReactNode
  SessionProvider: (props: { session: object; children: ReactNode }) => ReactNode
}

/** Slim root: keeps slot machinery alive without mounting Oracle's full layout tree. */
function SlimAnchorRoot(props: OutletProps): ReactNode {
  return props.renderSlot('gpui.bridge.outlet' as never, {})
}

/** Renders the shown surface into the frame through the original slot renderer. */
function BridgeOutlet(props: OutletProps): ReactNode {
  return [createElement(surfaces.Outlet, { ...props, key: 'frames' }), createElement(SettingsOutlet, { ...props, key: 'settings' })]
}

/** Renders the settings section the runtime document itself shows. */
function SettingsOutlet({ renderSlot }: OutletProps): ReactNode {
  useSyncExternalStore(
    (listener) => { shownListeners.add(listener); return () => { shownListeners.delete(listener) } },
    () => shownVersion,
  )
  if (shown === undefined) return null
  switch (shown.kind) {
    case 'settings.section':
      return createPortal(
        renderSlot(SETTINGS_MIRROR_SLOT, { close: () => { setShown(undefined) } }, { only: shown.id }),
        surfaceElement(),
        `${shown.kind}:${shown.id}`,
      )
  }
}

/** Registered `settings.section` entries as navigation rows. */
function sectionRows(ctx: Context): SectionRow[] {
  const entries = (ctx.get('slots') as Context['slots']).entriesOfSlot('settings.section' as never) as unknown as {
    options: { id?: string; order?: number; label?: string | (() => string) }
  }[]
  return entries
    .map(({ options }) => ({
      id: options.id ?? '',
      label: typeof options.label === 'function' ? options.label() : options.label ?? options.id ?? '',
      order: options.order ?? 0,
    }))
    .filter(row => row.id !== '')
    .sort((a, b) => a.order - b.order)
}

interface PluginRegistration {
  id: string
  factory: unknown
}

type ModuleApply = (this: unknown, ctx: Context) => unknown

/** Read a plain object member without narrowing the whole value at the module boundary. */
function objectValue(value: unknown): Record<string, unknown> | undefined {
  return typeof value === 'object' && value !== null ? value as Record<string, unknown> : undefined
}

/** Give one market module's slots service a register method that stamps the module id. */
function wrapModuleSlots(slots: object, module: string): object {
  return new Proxy(slots, {
    get(target, prop) {
      const value = Reflect.get(target, prop)
      if (typeof value !== 'function') return value
      const bound = value.bind(target) as (options: object, component: unknown) => () => void
      if (prop !== 'register') return bound
      return (options: object, component: unknown): () => void => (
        'module' in options ? bound(options, component) : bound({ ...options, module }, component)
      )
    },
  })
}

/** Overlay a plugin Context so every use of its slots service keeps that plugin's module identity. */
function wrapModuleContext(ctx: Context, module: string): Context {
  let slotsProxy: object | undefined
  return new Proxy(ctx, {
    get(target, prop, receiver) {
      const value = Reflect.get(target, prop, receiver)
      if (prop !== 'slots' || typeof value !== 'object' || value === null) return value
      slotsProxy ??= wrapModuleSlots(value, module)
      return slotsProxy
    },
  })
}

/** Wrap a plugin export's apply path; Loader accepts the same object shape with one replaced function. */
function wrapPluginExports(exports: unknown, module: string, seen = new WeakSet<object>()): unknown {
  const object = objectValue(exports)
  if (object === undefined || seen.has(object)) return exports
  seen.add(object)
  const wrapped: Record<string, unknown> = { ...object }
  if (typeof object.apply === 'function') {
    const apply = object.apply as ModuleApply
    wrapped.apply = function (this: unknown, ctx: Context): unknown {
      return apply.call(this, wrapModuleContext(ctx, module))
    }
  }
  if ('default' in object) wrapped.default = wrapPluginExports(object.default, module, seen)
  return wrapped
}

/** Wrap each market package factory; batch concatenation erases per-package script URLs in stack traces. */
function wrapRegistration(registration: PluginRegistration, marketIds: ReadonlySet<string>): PluginRegistration {
  if (!marketIds.has(registration.id) || typeof registration.factory !== 'function') return registration
  const factory = registration.factory as (require: unknown) => unknown
  return {
    ...registration,
    factory(require: unknown): unknown {
      return wrapPluginExports(factory(require), registration.id)
    },
  }
}

/** Intercept live bundle registrations after the module system adopts the page-global facade. */
function installProvenancePatch(graph: WebBootGraph): void {
  const marketIds = new Set(graph.entries.map(entry => entry.id).filter(id => !id.startsWith('@deepseek-ai/')))
  const load = registrationQueue.load.bind(registrationQueue)
  registrationQueue.load = registration => { load(wrapRegistration(registration, marketIds)) }
}

const SLIM_CORE_ENTRIES = new Set([
  CLIENT_MODULES_ID,
  '@deepseek-ai/dsh-api-session-controller',
  '@deepseek-ai/dsh-client-ui-renderer',
  '@deepseek-ai/dsh-client-ui-layout',
  '@deepseek-ai/dsh-client-ui-session',
  '@deepseek-ai/dsh-client-ui-session-status',
  '@deepseek-ai/dsh-client-ui-chat',
  '@deepseek-ai/dsh-client-ui-sidebar',
  // Right-sidebar capabilities are composable services, not product-only
  // leaves: market sidebars enumerate their guide entries. Omitting these two
  // removes the terminal and browser cards those market sidebars compose.
  '@deepseek-ai/dsh-client-ui-sidebar-browser',
  '@deepseek-ai/dsh-client-ui-sidebar-terminal',
])

type SlimSlotSpec = { kind: string; scope: 'root' | 'session' }

/** Slots declared by product leaf entries Slim Anchor omits. */
const SLIM_SLOT_DECLARERS: Readonly<Record<string, Record<string, SlimSlotSpec>>> = {
  '@deepseek-ai/dsh-client-ui-approval': {
    'conversation.approval.detail': { kind: 'single', scope: 'session' },
  },
  '@deepseek-ai/dsh-client-ui-deliverables': {
    'deliverables.file.actions': { kind: 'list', scope: 'session' },
    'deliverables.review.file.actions': { kind: 'list', scope: 'session' },
  },
  '@deepseek-ai/dsh-client-ui-model-selection': {
    'conversation.input.model.label': { kind: 'single', scope: 'session' },
    'conversation.input.model.options': { kind: 'list', scope: 'session' },
    'conversation.input.model.pane': { kind: 'keyed', scope: 'session' },
  },
  '@deepseek-ai/dsh-client-ui-plugin-manager': {
    'plugins.add.actions': { kind: 'list', scope: 'root' },
    'plugins.tab': { kind: 'list', scope: 'root' },
    'plugins.item': { kind: 'list', scope: 'root' },
    'plugins.bundle.activation': { kind: 'keyed', scope: 'root' },
    'plugins.bundle.config': { kind: 'keyed', scope: 'root' },
    'plugins.row.config': { kind: 'keyed', scope: 'root' },
    'plugins.detail.actions': { kind: 'list', scope: 'root' },
    'plugins.detail.badge': { kind: 'list', scope: 'root' },
    'plugins.detail.section': { kind: 'list', scope: 'root' },
  },
  '@deepseek-ai/dsh-client-ui-settings-account': {
    'settings.launcher.notifications': { kind: 'single', scope: 'root' },
  },
  '@deepseek-ai/dsh-client-ui-settings-general': {
    'settings.action': { kind: 'list', scope: 'root' },
    'settings.close': { kind: 'single', scope: 'root' },
    'settings.general.item': { kind: 'list', scope: 'root' },
    'settings.header': { kind: 'single', scope: 'root' },
    'settings.launcher': { kind: 'single', scope: 'root' },
    'settings.onboarding': { kind: 'list', scope: 'root' },
    'settings.section': { kind: 'list', scope: 'root' },
    'settings.section.icon': { kind: 'list', scope: 'root' },
    'settings.trigger': { kind: 'single', scope: 'root' },
  },
  '@deepseek-ai/dsh-client-ui-settings-models': {
    'settings.models.footer': { kind: 'list', scope: 'root' },
    'settings.models.provider-card': { kind: 'keyed', scope: 'root' },
    'settings.models.sign-in': { kind: 'single', scope: 'root' },
  },
  '@deepseek-ai/dsh-client-ui-sidebar-documentpreview': {
    'sidebar.right.tab.document': { kind: 'keyed', scope: 'session' },
    'sidebar.right.tab.document.action': { kind: 'keyed', scope: 'session' },
    'sidebar.right.tab.document.actions': { kind: 'list', scope: 'session' },
    'sidebar.right.tab.document.office.pdf': { kind: 'keyed', scope: 'session' },
    'sidebar.right.tab.document.unpreviewable': { kind: 'list', scope: 'session' },
  },
  '@deepseek-ai/dsh-client-ui-sidebar-files': {
    'sidebar.right.tab.files.actions': { kind: 'list', scope: 'session' },
  },
  '@deepseek-ai/dsh-client-ui-subagent': {
    'sidebar.chat.conversation': { kind: 'single', scope: 'session' },
  },
  '@deepseek-ai/dsh-client-ui-tool': {
    'tool.call.images': { kind: 'single', scope: 'session' },
    'tool.call.toolview': { kind: 'keyed', scope: 'session' },
  },
  '@deepseek-ai/dsh-client-ui-trajectory': {
    'conversation.trajectory.images': { kind: 'single', scope: 'session' },
  },
  '@deepseek-ai/dsh-client-ui-user-questions': {
    'conversation.plan-review.actions': { kind: 'list', scope: 'session' },
  },
}

interface SlimGraph {
  graph: WebBootGraph
  omitted: ReadonlySet<string>
}

/**
 * Remove product-only leaf entries from the hidden runtime while keeping the
 * core service/slot owners and every market entry, closed over declared inject
 * edges. Batch URLs still carry their original code; activation is what Slim
 * Anchor avoids here, so dormant factories can be pruned without materializing.
 */
function slimBootGraph(graph: WebBootGraph): SlimGraph {
  const keep = new Set<string>()
  for (const row of graph.entries) {
    if (SLIM_CORE_ENTRIES.has(row.id) || !row.id.startsWith('@deepseek-ai/')) keep.add(row.id)
  }
  const slim = keepClosed(graph, keep, row => row.inject ?? [])
  return {
    graph: slim,
    omitted: new Set(graph.entries.map(row => row.id).filter(id => !keep.has(id))),
  }
}

/**
 * Close `keep` over the rows each kept row names through `edges`, then drop
 * every other row from the entries and batches. Mutates `keep`.
 */
function keepClosed(
  graph: WebBootGraph,
  keep: Set<string>,
  edges: (row: WebBootGraph['entries'][number]) => readonly string[],
): WebBootGraph {
  const rows = new Map(graph.entries.map(row => [row.id, row]))
  for (let changed = true; changed;) {
    changed = false
    for (const id of [...keep]) {
      const row = rows.get(id)
      if (row === undefined) continue
      for (const name of edges(row)) {
        const dependency = rows.has(name) ? name : stripClientSuffix(name)
        if (rows.has(dependency) && !keep.has(dependency)) {
          keep.add(dependency)
          changed = true
        }
      }
    }
  }
  const entries = graph.entries.filter(row => keep.has(row.id))
  const batches = graph.batches
    .map(batch => ({ ...batch, entries: batch.entries.filter(id => keep.has(id)) }))
    .filter(batch => batch.entries.length > 0)
  return { ...graph, entries, batches }
}

/** Market client halves the native shell holds back (`#inert=…&settings=…&idle=…`, from the install-time scan). */
interface ClientDeferral {
  /** Provably do nothing when applied: never activated. */
  inert: ReadonlySet<string>
  /** Contribute only `settings.section` rows: activated when settings first asks for sections. */
  settings: ReadonlySet<string>
  /** Contribute only to surfaces the user opens: activated once the runtime has painted. */
  idle: ReadonlySet<string>
}

function readDeferral(): ClientDeferral {
  const params = new URLSearchParams(window.location.hash.slice(1))
  const list = (key: string): Set<string> => new Set((params.get(key) ?? '').split(',').filter(Boolean))
  return { inert: list('inert'), settings: list('settings'), idle: list('idle') }
}

/** Delay after the slim runtime paints before idle-held halves activate. */
const DEFERRED_IDLE_MS = 1500

/**
 * `graph` without the `held` rows, except any a remaining row requests
 * through `inject` or `external`: inert proves applying does nothing, not that
 * nobody consumes the package's exports.
 */
function withoutHeld(graph: WebBootGraph, held: ReadonlySet<string>): WebBootGraph {
  if (held.size === 0) return graph
  const keep = new Set(graph.entries.map(row => row.id).filter(id => !held.has(id)))
  return keepClosed(graph, keep, row => [...(row.inject ?? []), ...(row.external ?? [])])
}

const marketIds = (graph: WebBootGraph): string[] => graph.entries.map(row => row.id).filter(id => !id.startsWith('@deepseek-ai/'))

/** Entries the module system reports failed after its last reconciliation, as `id: message`. */
function entryFailures(modules: ReturnType<typeof createClientModuleSystem>): string[] {
  return modules.entries.state.getSnapshot().failures.map(failure => `${failure.id}: ${failure.message}`.slice(0, 300))
}

/** Activates a held stage; a no-op until the slim runtime has booted, and for a stage already woken. */
let wakeDeferred: (stage: 'settings' | 'idle') => void = () => {}

/**
 * Arm the held stages: each wake re-syncs the live entries to the slim graph
 * minus what is still held. Every sync is a superset of the last, so the
 * reconcile only ever adds entries.
 */
function armDeferral(
  modules: ReturnType<typeof createClientModuleSystem>,
  slim: WebBootGraph,
  deferral: ClientDeferral,
  held: Set<string>,
): void {
  const stages = { settings: new Set(deferral.settings), idle: new Set(deferral.idle) }
  let queue = Promise.resolve()
  wakeDeferred = stage => {
    const ids = stages[stage]
    if (ids.size === 0) return
    stages[stage] = new Set()
    for (const id of ids) held.delete(id)
    const next = withoutHeld(slim, held)
    queue = queue
      .then(() => modules.entries.sync(next))
      .then(() => {
        const live = new Set(next.entries.map(row => row.id))
        postNative({
          kind: 'deferral',
          stage,
          activated: [...ids].filter(id => live.has(id)),
          held: [...held].filter(id => !live.has(id)).length,
          ms: performance.now(),
          failures: entryFailures(modules),
        })
        publishCatalog()
        for (const listener of sectionListeners) listener()
      }, (error: unknown) => {
        postNative({
          kind: 'slotError',
          key: `deferred:${stage}`,
          message: error instanceof Error ? `${error.name}: ${error.message}` : String(error),
          abdicated: false,
        })
      })
  }
  setTimeout(() => { wakeDeferred('idle') }, DEFERRED_IDLE_MS)
}

/** Declarations needed only when their product owner is one of the omitted entries. */
function slimFallbackChildren(omitted: ReadonlySet<string>): Record<string, SlimSlotSpec> {
  return Object.fromEntries(Object.entries(SLIM_SLOT_DECLARERS).flatMap(([owner, slots]) => (
    omitted.has(owner) ? Object.entries(slots) : []
  )))
}

/**
 * Read the Host's composed client graph. The page's `<base>` is the site root,
 * where Host routes live.
 * @returns the graph, with a static row for the module system when the Host lists none.
 */
async function readGraph(): Promise<WebBootGraph> {
  const root = new URL(document.baseURI)
  const response = await fetch(new URL(CLIENT_BOOT_PATH.slice(1), root), { credentials: 'same-origin' })
  if (!response.ok) throw new Error(`plugin bridge: ${CLIENT_BOOT_PATH} answered ${response.status}`)
  const graph = await response.json() as WebBootGraph
  const absolute = (url: string): string => new URL(url, root).href
  for (const entry of graph.entries) entry.url = absolute(entry.url)
  for (const batch of graph.batches) batch.url = absolute(batch.url)
  // The module system package boots the others, so this runtime links it
  // statically; its row is adopted from that bootstrap module, never fetched.
  if (!graph.entries.some(entry => entry.id === CLIENT_MODULES_ID)) {
    graph.entries.unshift({ id: CLIENT_MODULES_ID, url: '', rev: 'static', inject: [], immediately: true })
    graph.batches.unshift({ phase: 'bootstrap', url: '', rev: 'static', entries: [CLIENT_MODULES_ID] })
  }
  return graph
}

async function boot(ctx: Context): Promise<void> {
  if (FULL_CLIENT) return bootFullClient(ctx)
  installOverlayHitPush()
  // Modal portals of the hidden product UI escape the offscreen host element.
  // They are not part of a GPUI surface, so keep them out of the composited page.
  const isolation = document.createElement('style')
  isolation.textContent = 'body > div:not(#root):not(#dsh-plugin-surface):not(#dsh-plugin-host):not(#dsh-plugin-titles):has([role="dialog"][aria-modal="true"]) { display: none !important; }'
  document.head.append(isolation)
  const slim = slimBootGraph(await readGraph())
  const deferral = readDeferral()
  const held = new Set([...deferral.inert, ...deferral.settings, ...deferral.idle])
  const graph = withoutHeld(slim.graph, held)
  const modules = createClientModuleSystem(
    registrationQueue as unknown as ClientModuleLoaderTarget,
    { id: CLIENT_MODULES_ID, exports: modulesClient },
    { boot: graph, staticModules: getStaticModules() },
  )
  // Attribute every market half, held ones included, for when they wake.
  installProvenancePatch(slim.graph)
  await Promise.all(modules.manifest.plugins
    .filter(row => row.immediately)
    .map(row => modules.prefetch(row.id).catch((_prefetchError: unknown) => {
      // Prefetch only starts transport early; the Loader import reports a failed bundle.
    })))
  await bootClient({ ctx, modules, manifest: modules.manifest })
  const host = document.getElementById('root') ?? document.createElement('div')
  host.id = 'root'
  host.setAttribute('aria-hidden', 'true')
  host.style.cssText = 'position:fixed;inset:0;width:100vw;height:100vh;overflow:hidden;visibility:hidden;pointer-events:none'
  host.hidden = false
  if (host.parentElement === null) document.body.append(host)
  installGhostHost(host)
  const slots = ctx.get('slots') as Context['slots']
  slots.inject('root', () => slots.register(
    {
      name: 'root',
      id: 'gpui.slim-anchor',
      priority: -1000,
      registrant: BRIDGE_REGISTRANT,
      children: { 'gpui.bridge.outlet': { kind: 'list', scope: 'root' } },
    } as never,
    SlimAnchorRoot as never,
  ) as never)
  slots.inject('gpui.bridge.outlet' as never, () => slots.register(
    {
      name: 'gpui.bridge.outlet',
      id: 'gpui.plugin-bridge',
      registrant: BRIDGE_REGISTRANT,
      children: { ...mirrorChildren(slimFallbackChildren(slim.omitted)), [SETTINGS_MIRROR_SLOT]: { kind: 'list', scope: 'root' } },
    } as never,
    BridgeOutlet as never,
  ) as never)
  ctx.effect(() => slots.onEntryError((key, _registration, error, info) => {
    postNative({
      kind: 'slotError',
      key,
      message: error instanceof Error ? `${error.name}: ${error.message}\n${error.stack ?? ''}` : String(error),
      abdicated: info.abdicated,
    })
  }), 'gpui bridge: slot error diagnostics')
  ctx.on('slots/changed', (key: string) => {
    if (key === 'settings.section') {
      surfaces.syncTwins(key as MappedSlot)
      for (const listener of sectionListeners) listener()
    }
    if (key in MAPPED_SLOTS) {
      surfaces.syncTwins(key as MappedSlot)
      for (const listener of sectionListeners) listener()
    }
    publishCatalog()
  })
  for (const slot of Object.keys(MAPPED_SLOTS) as MappedSlot[]) surfaces.syncTwins(slot)
  surfaces.syncTwins('settings.section' as MappedSlot)
  await mountClient(ctx, host)
  publishCatalog()
  publishThemeDirty()
  const live = new Set(graph.entries.map(row => row.id))
  postNative({
    kind: 'deferral',
    stage: 'boot',
    activated: marketIds(graph),
    held: [...held].filter(id => !live.has(id)).length,
    ms: performance.now(),
    failures: entryFailures(modules),
  })
  armDeferral(modules, slim.graph, deferral, held)
}

/**
 * Install the stylesheets of the statically linked platform libraries
 * (primitives, slots, dock), as the renderer would for materialized module
 * records: one `<style data-plugin data-path>` per sheet, ahead of every
 * module sheet so dependents keep overriding them. The runtime links these
 * libraries into its own bundle, so they never materialize as records here
 * and their modal, menu and control styles would otherwise be absent.
 */
function installStaticModuleStyles(resolveAsset: (reference: string) => string): void {
  const sheets: HTMLStyleElement[] = []
  for (const manifest of getStaticModules()) {
    let stylesheets: NonNullable<ReturnType<NonNullable<typeof manifest.meta>>['stylesheets']>
    try {
      stylesheets = manifest.meta?.().stylesheets ?? {}
    } catch (error) {
      console.error(`plugin bridge: styles of ${manifest.id} failed`, error)
      continue
    }
    for (const [path, descriptor] of Object.entries(stylesheets)) {
      const selector = `style[data-plugin="${CSS.escape(manifest.id)}"][data-path="${CSS.escape(path)}"]`
      if (document.head.querySelector(selector) !== null) continue
      try {
        const element = document.createElement('style')
        element.setAttribute('data-plugin', manifest.id)
        element.setAttribute('data-path', path)
        element.textContent = descriptor.text({ asset: resolveAsset })
        sheets.push(element)
      } catch (error) {
        console.error(`plugin bridge: ${path} of ${manifest.id} failed`, error)
      }
    }
  }
  document.head.prepend(...sheets)
}

/**
 * Boot the genuine Web client over the whole window, as the desktop shell
 * does: every boot entry, the darwin frame (`data-platform`, as the desktop
 * preload marks it, set once services have booted) and a visible,
 * interactive `#root`. Native GPUI stops
 * drawing beneath once the client reports its first paint.
 */
async function bootFullClient(ctx: Context): Promise<void> {
  installOverlayHitPush()
  const graph = await readGraph()
  const modules = createClientModuleSystem(
    registrationQueue as unknown as ClientModuleLoaderTarget,
    { id: CLIENT_MODULES_ID, exports: modulesClient },
    { boot: graph, staticModules: getStaticModules() },
  )
  installProvenancePatch(graph)
  await Promise.all(modules.manifest.plugins
    .filter(row => row.immediately)
    .map(row => modules.prefetch(row.id).catch((_prefetchError: unknown) => {
      // Prefetch only starts transport early; the Loader import reports a failed bundle.
    })))
  await bootClient({ ctx, modules, manifest: modules.manifest })
  // The darwin frame (traffic-light clearance, title-strip drag rows) is
  // layout only. Services boot first so they take their web paths: under the
  // marker they would require Electron's `window.dshDesktop` bridges.
  document.documentElement.dataset.platform = 'darwin'
  // In normal flow, as in the Web page: portals (dialogs, menus) are
  // positioned body children that must paint above the application root.
  const host = document.getElementById('root') ?? document.createElement('div')
  host.id = 'root'
  host.style.cssText = 'width:100vw;height:100vh;overflow:hidden'
  host.hidden = false
  if (host.parentElement === null) document.body.append(host)
  const slots = ctx.get('slots') as Context['slots']
  ctx.effect(() => slots.onEntryError((key, _registration, error, info) => {
    postNative({
      kind: 'slotError',
      key,
      message: error instanceof Error ? `${error.name}: ${error.message}\n${error.stack ?? ''}` : String(error),
      abdicated: info.abdicated,
    })
  }), 'gpui bridge: slot error diagnostics')
  ctx.on('slots/changed', () => publishCatalog())
  installStaticModuleStyles(reference => modules.resolveAsset(reference))
  await mountClient(ctx, host)
  publishCatalog()
  publishThemeDirty()
  // Two frames: React has committed the shell and WebKit has painted it.
  requestAnimationFrame(() => requestAnimationFrame(() => {
    fullClientMounted = true
    // Republish hit regions now that the client may claim the window.
    window.dispatchEvent(new Event('resize'))
    postNative({ kind: 'clientReady' })
  }))
}

const ctx = new Context()
const surfaces = new SurfaceHost(ctx, id => window.parent.document.querySelector<HTMLIFrameElement>(
  `iframe[data-plugin-surface="${CSS.escape(id)}"]`,
))
const bridge: PluginBridge = {
  ready: boot(ctx),
  sections: () => {
    // Only the open settings page asks for sections.
    wakeDeferred('settings')
    return ctx.get('slots') === undefined ? [] : sectionRows(ctx)
  },
  subscribe(listener) {
    sectionListeners.add(listener)
    return () => { sectionListeners.delete(listener) }
  },
  show(content) { setShown(content) },
  clear() { setShown(undefined) },
  catalog: () => (ctx.get('slots') === undefined ? [] : surfaces.catalog()),
  unhosted: () => (ctx.get('slots') === undefined ? [] : surfaces.unhosted()),
  attach: (id, content) => surfaces.attach(id, content),
  attachShared: (id, content, seat) => surfaces.attachShared(id, content, seat),
  detach(id) { surfaces.detach(id) },
  measure: id => surfaces.measure(id),
  attachSelf: content => surfaces.attachSelf(content),
  measureSelf: () => surfaces.measureSelf(),
  takeCallbacks: () => surfaces.takeCallbacks(),
  setSession(id) {
    if (surfaces.session === id) return
    surfaces.session = id
    retainShownSession(id)
    for (const slot of Object.keys(MAPPED_SLOTS) as MappedSlot[]) surfaces.syncTwins(slot)
  },
}
/** Retained reference to the Session GPUI shows; released when another is shown. */
let shownReference: { release(): void } | undefined

/** Hold the Session GPUI shows so session-scoped mirrors render in its scope. */
function retainShownSession(id: string | undefined, retry = true): void {
  shownReference?.release()
  shownReference = undefined
  surfaces.sessionReference = undefined
  const sessions = (ctx as never as { get(name: string): unknown }).get('sessions') as {
    retain(id: string, options: object): { release(): void }
    refresh(): Promise<void>
  } | undefined
  if (id !== undefined && sessions !== undefined) {
    try {
      shownReference = sessions.retain(id, { source: 'mainView', facets: { conversation: true } })
      surfaces.sessionReference = shownReference
    } catch (error) {
      if (!(error instanceof Error) || !error.message.includes('unknown session') || !retry) throw error
      void sessions.refresh().then(() => {
        if (surfaces.session !== id) return
        try {
          retainShownSession(id, false)
        } catch (retryError) {
          console.warn('plugin bridge: session unavailable', retryError)
        }
      }, () => undefined)
      return
    }
  }
  surfaces.refresh()
}

bridge.ready.then(() => {
  if (surfaces.session !== undefined) retainShownSession(surfaces.session)
  for (const listener of sectionListeners) listener()
}, (reason: unknown) => {
  console.error('plugin bridge: boot failed', reason)
})
;(globalThis as { __dshPluginBridge?: PluginBridge }).__dshPluginBridge = bridge
