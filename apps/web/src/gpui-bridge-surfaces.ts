/**
 * Plugin surfaces beyond Settings for the GPUI plugin runtime. Each mapped
 * slot is declared under a private mirror key by the runtime's outlet entry;
 * every third-party registration in the original slot gets a twin there, so
 * the outlet may render it under the slot ownership rules. A surface is one
 * GPUI-owned `plugin-surface.html` frame: the runtime portals the requested
 * content into that frame's body and mirrors the runtime document's styles
 * and theme attributes into it, so several frames share one runtime.
 * @module apps/web/src/gpui-bridge-surfaces
 */
import { createElement, useSyncExternalStore } from 'react'
import type { CSSProperties, ReactNode } from 'react'
import { createPortal } from 'react-dom'
import type { Context } from '@deepseek-ai/cordis'
import type {} from '@deepseek-ai/dsh-client-ui-renderer/client'
import { guideTabInfoFactory, tabInfoFactory } from '@deepseek-ai/dsh-client-ui-sidebar-right/src/client/tab-info.ts'

/** Slots GPUI hosts, with the dispatch kind of their original declaration. */
export const MAPPED_SLOTS = {
  'sidebar.right.pane.tab': 'keyed',
  'sidebar.right.pane.tab.title': 'keyed',
  'conversation.session.header.utilities': 'list',
  'shell.overlay': 'list',
  'sidebar.panellist': 'list',
  'sidebar.footer.action': 'list',
  'main': 'keyed',
  'conversation.session.panel.section': 'list',
  'plugins.bundle.config': 'keyed',
  'plugins.bundle.activation': 'keyed',
  'conversation.input.overlay': 'list',
  'conversation.input.left': 'list',
  'conversation.input.right': 'list',
  'conversation.input.activity': 'single',
  'conversation.input.dock': 'list',
  'sidebar.right.tab.guide': 'chain',
  'conversation.view': 'list',
  'settings.models.footer': 'list',
  'plugins.item': 'list',
  'plugins.row.config': 'keyed',
  'plugins.detail.actions': 'list',
  'plugins.detail.badge': 'list',
  'plugins.detail.section': 'list',
  'shell.bottom': 'single',
  'sidebar.brand.name': 'single',
} as const

/**
 * Why GPUI does not host a slot's third-party entries: `wrapper` slots wrap
 * the original's React components, which GPUI does not render; `pending`
 * slots have a GPUI seat whose plugin entries GPUI does not show yet. Every
 * slot of the client slot catalog is either mapped or listed here.
 */
export type UnhostedReason = 'wrapper' | 'pending'

/** Client slots GPUI does not host, by reason. */
export const UNHOSTED_SLOTS: Readonly<Record<string, UnhostedReason>> = {
  'contextMenu.content': 'pending',
  'contextMenu.icon': 'pending',
  'conversation.approval.detail': 'pending',
  'conversation.chat.aside': 'pending',
  'conversation.chat.assistant-actions': 'pending',
  'conversation.chat.commandview': 'pending',
  'conversation.chat.flow': 'pending',
  'conversation.chat.markdown.fence': 'wrapper',
  'conversation.chat.message.images': 'pending',
  'conversation.chat.node': 'pending',
  'conversation.chat.reasoning.body': 'pending',
  'conversation.chat.text-interaction': 'pending',
  'conversation.chat.turnTail': 'pending',
  'conversation.chat.user.before': 'pending',
  'conversation.chat.user.images': 'pending',
  'conversation.composer': 'pending',
  'conversation.composer.bar': 'pending',
  'conversation.composer.dock': 'pending',
  'conversation.header': 'pending',
  'conversation.header.leading': 'pending',
  'conversation.hero.agentPreset': 'pending',
  'conversation.hero.brand.mark': 'pending',
  'conversation.hero.frame': 'wrapper',
  'conversation.hero.options': 'pending',
  'conversation.hero.workspace': 'pending',
  'conversation.hero.workspace.directoryFlow': 'pending',
  'conversation.input.attachments': 'pending',
  'conversation.input.model': 'pending',
  'conversation.input.model.label': 'pending',
  'conversation.input.model.options': 'pending',
  'conversation.input.model.pane': 'pending',
  'conversation.input.permission': 'pending',
  'conversation.input.placeholder': 'pending',
  'conversation.input.plan': 'pending',
  'conversation.plan-review.actions': 'pending',
  'conversation.session': 'pending',
  'conversation.session.header': 'pending',
  'conversation.session.header.actions': 'pending',
  'conversation.session.header.corner': 'pending',
  'conversation.session.header.lineage': 'pending',
  'conversation.session.header.views.actions': 'pending',
  'conversation.session.panel.environment.row': 'pending',
  'conversation.session.panel.indicator': 'pending',
  'conversation.session.panel.section.actions': 'pending',
  'conversation.trajectory.images': 'pending',
  'conversation.user.text.node': 'pending',
  'deliverables.file.actions': 'pending',
  'deliverables.review.file.actions': 'pending',
  'forge.change-request.card.actions': 'pending',
  'forge.changes.file.menu': 'pending',
  'forge.changes.toolbar': 'pending',
  'forge.diff.comment.actions': 'pending',
  'forge.diff.line.annotation': 'pending',
  'forge.review.conversation': 'pending',
  'main.conversation': 'pending',
  'plugins.add.actions': 'pending',
  'plugins.tab': 'pending',
  'rightbar': 'pending',
  'rightbar.session': 'pending',
  'root': 'pending',
  'settings.action': 'pending',
  'settings.close': 'pending',
  'settings.general.item': 'pending',
  'settings.header': 'pending',
  'settings.launcher': 'pending',
  'settings.launcher.notifications': 'pending',
  'settings.models.provider-card': 'pending',
  'settings.models.sign-in': 'pending',
  'settings.notice': 'pending',
  'settings.onboarding': 'pending',
  'settings.remoteConnection.content': 'pending',
  'settings.remoteConnection.extensions': 'pending',
  'settings.section.icon': 'pending',
  'settings.trigger': 'pending',
  'shell.leading': 'pending',
  'shell.quota-notice': 'pending',
  'sidebar': 'pending',
  'sidebar.brand.mark': 'pending',
  'sidebar.chat.conversation': 'pending',
  'sidebar.panellist.actions': 'pending',
  'sidebar.panellist.trailing': 'pending',
  'sidebar.right.tab.document': 'pending',
  'sidebar.right.tab.document.action': 'pending',
  'sidebar.right.tab.document.actions': 'pending',
  'sidebar.right.tab.document.office.pdf': 'pending',
  'sidebar.right.tab.document.unpreviewable': 'pending',
  'sidebar.right.tab.files.actions': 'pending',
  'sidebar.right.tab.guide.actions': 'pending',
  'sidebar.right.tab.guide.entry': 'pending',
  'sidebar.right.tab.menu.item': 'pending',
  'sidebar.session.action': 'wrapper',
  'sidebar.session.row.hover': 'pending',
  'sidebar.session.row.leading': 'pending',
  'sidebar.session.row.trailing': 'pending',
  'sidebar.settings': 'pending',
  'sidebar.toggle.badge': 'pending',
  'sidebar.workspaces': 'pending',
  'sidebar.workspaces.directoryFlow': 'pending',
  'sidebar.workspaces.session.menu.item': 'pending',
  'sidebar.workspaces.session.row.action': 'pending',
  'tool.call.images': 'pending',
  'tool.call.toolview': 'pending',
  'tool.view.cordis': 'pending',
  'workspace.picker.directoryFlow': 'pending',
  'workspace.toast': 'pending',
}

/**
 * Oracle Factory surfaces the bridge knows about. Factories are reusable
 * owner-registered assemblies rather than injection slots, so they cannot be
 * represented in `UNHOSTED_SLOTS`; this catalog records their scope and
 * whether the bridge can render them yet. `settings.section.view` is already
 * rendered for GPUI's settings seat.
 */
export const FACTORY_SLOTS = {
  'conversation.approval.card': { scope: 'session', hosted: false },
  'conversation.chat.user.content': { scope: 'session', hosted: false },
  'conversation.content': { scope: 'session-maybe', hosted: false },
  'conversation.user.text': { scope: 'session', hosted: false },
  'settings.section.view': { scope: 'root', hosted: true },
  'workspace.picker': { scope: 'root', hosted: false },
} as const

/** One catalogued Oracle Factory surface. */
export type FactorySlot = keyof typeof FACTORY_SLOTS

/** One mapped slot name. */
export type MappedSlot = keyof typeof MAPPED_SLOTS

/**
 * Product entries of mapped slots that GPUI draws natively; mirroring them too
 * would paint each twice. Keyed by registration `id`.
 */
const NATIVE_DRAWN: Partial<Record<MappedSlot, readonly string[]>> = {
  'conversation.input.dock': ['todo', 'goal', 'queue'],
}

/** Whether the bridge mirrors `entry` of `slot`: third-party and not drawn natively. */
export function isBridged(slot: MappedSlot, entry: Pick<Stored, 'module' | 'registrant' | 'options'>): boolean {
  if (!isThirdParty(entry)) return false
  const id = entry.options.id
  return id === undefined || !(NATIVE_DRAWN[slot]?.includes(id) ?? false)
}

/** Registrant of the runtime's own entries. */
export const BRIDGE_REGISTRANT = 'gpui-plugin-bridge'

/** Private key mirroring `slot` under the runtime outlet. */
export function mirrorKey(slot: MappedSlot): string {
  return `gpui.bridge.${slot}`
}

/** Slot-level injections the original declarations carry, which entry components rely on. */
const MIRROR_INJECT: Partial<Record<MappedSlot, object>> = {
  'sidebar.right.pane.tab': { hooks: { tabInfo: tabInfoFactory } },
  'sidebar.right.pane.tab.title': { hooks: { tabInfo: tabInfoFactory } },
  'sidebar.right.tab.guide': { hooks: { tabInfo: guideTabInfoFactory } },
}

/** Child declarations of the runtime outlet: one root-scoped mirror per mapped slot. */
export function mirrorChildren(extra: Record<string, { kind: string; scope: 'root' | 'session' }> = {}): Record<string, { kind: string; scope: 'root' | 'session'; inject?: object }> {
  return {
    ...Object.fromEntries(Object.entries(MAPPED_SLOTS).map(([slot, kind]) => {
      const inject = MIRROR_INJECT[slot as MappedSlot]
      const scope = SESSION_SLOTS.has(slot as MappedSlot) ? 'session' as const : 'root' as const
      return [mirrorKey(slot as MappedSlot), { kind, scope, ...inject === undefined ? {} : { inject } }]
    })),
    ...extra,
  }
}

/**
 * Mapped slots whose mirrors keep the original's Session scope, so their
 * entries read the shown Session's standard props (`useSession`, `sessionId`).
 * Their surfaces render only while the runtime holds a reference to that Session.
 */
const SESSION_SLOTS: ReadonlySet<MappedSlot> = new Set([
  'sidebar.right.pane.tab', 'sidebar.right.pane.tab.title', 'sidebar.right.tab.guide',
  'conversation.view', 'conversation.session.panel.section', 'conversation.input.overlay',
  'conversation.input.left', 'conversation.input.right', 'conversation.input.activity', 'conversation.input.dock',
])

/** What one surface frame shows. */
export type SurfaceContent =
  | { kind: 'settings.section'; id: string }
  | { kind: 'factory'; factory: FactorySlot; props?: Record<string, unknown> }
  | { kind: 'slot'; slot: MappedSlot; key?: string; tabKind?: string; only?: string; owner?: Record<string, unknown> }

/** Content size of one surface in CSS pixels, with the rectangles that take clicks. */
interface SurfaceSize {
  width: number
  height: number
  rects: { x: number; y: number; width: number; height: number }[]
  composer?: ComposerStyle
}

/** Window-relative CSS rectangle GPUI reserved for one shared-overlay surface. */
export interface SharedSeat { x: number; y: number; width: number; height: number; visible?: boolean }

/** One third-party registration of a mapped slot. */
export interface SlotRow { slot: MappedSlot; key?: string; id?: string; label?: string; order: number; module?: string }

/** One third-party registration of a slot GPUI does not host. */
export interface UnhostedRow { slot: string; unhosted: UnhostedReason; key?: string; id?: string; module?: string }

export interface Stored {
  component: unknown
  options: { key?: string; id?: string; order?: number; label?: string | (() => string); priority?: number }
  select?: (owner: object) => unknown
  inject?: (...args: never[]) => Record<string, unknown>
  children?: Record<string, unknown>
  store?: unknown
  locale?: string
  registrant?: string
  module?: string
}

interface SlotsFace {
  entries(key: string): readonly Stored[]
  register(options: object, component: unknown): () => void
}

/** Whether a registration comes from a third-party package rather than the product or this runtime. */
export function isThirdParty(entry: Pick<Stored, 'module' | 'registrant'>): boolean {
  if (entry.registrant === BRIDGE_REGISTRANT) return false
  const dynamic = (name: string | undefined): boolean => name?.startsWith('dyn/') === true
  return dynamic(entry.module) || dynamic(entry.registrant)
    || (entry.module !== undefined && !entry.module.startsWith('@deepseek-ai/'))
}

const INTRINSIC_BOX_PROPERTIES = new Set(['height', 'min-height', 'max-height', 'width', 'min-width', 'max-width'])

/**
 * Temporarily relax percentage stylesheet box constraints. Measurement is
 * synchronous, so the original rules are restored before paint; viewport and
 * fixed pixel caps keep their oracle meaning because the shared overlay already
 * has the window's real viewport.
 */
function relaxPercentageRuleConstraints(ownerDocument: Document, probeElements: readonly HTMLElement[]): () => void {
  const touched: { style: CSSStyleDeclaration; property: string; value: string; priority: string }[] = []
  const applies = (rule: CSSStyleRule): boolean => {
    try {
      return probeElements.some(element => element.matches(rule.selectorText))
    } catch (_invalidSelector: unknown) {
      return false
    }
  }
  const visit = (rules: CSSRuleList): void => {
    for (let index = 0; index < rules.length; index += 1) {
      const rule = rules[index]
      const nested = (rule as Partial<CSSGroupingRule>).cssRules
      if (nested !== undefined) visit(nested)
      const style = (rule as Partial<CSSStyleRule>).style
      if (style === undefined || !applies(rule as CSSStyleRule)) continue
      for (let propertyIndex = 0; propertyIndex < style.length; propertyIndex += 1) {
        const property = style[propertyIndex]
        if (property === undefined || !INTRINSIC_BOX_PROPERTIES.has(property)) continue
        const value = style.getPropertyValue(property)
        if (!value.includes('%')) continue
        const relaxed = property.startsWith('max-') ? 'none' : property.startsWith('min-') ? '0' : 'auto'
        touched.push({ style, property, value, priority: style.getPropertyPriority(property) })
        style.setProperty(property, relaxed, style.getPropertyPriority(property))
      }
    }
  }
  for (const sheet of ownerDocument.styleSheets) {
    try {
      visit(sheet.cssRules)
    } catch (_inaccessibleSheet: unknown) {
      // Cross-origin sheets cannot constrain the locally mirrored plugin entries.
    }
  }
  return () => {
    for (const change of touched.reverse()) {
      change.style.setProperty(change.property, change.value, change.priority)
    }
  }
}

const MEASURE_SANDBOXES = new WeakMap<Document, HTMLElement>()

/** Off-body measurement host, so probes do not fire body subtree observers. */
function measureSandbox(ownerDocument: Document): HTMLElement {
  const existing = MEASURE_SANDBOXES.get(ownerDocument)
  if (existing !== undefined) return existing
  const host = ownerDocument.createElement('dsh-measure-sandbox')
  host.setAttribute('aria-hidden', 'true')
  host.style.cssText = 'position:fixed;left:-10000px;top:0;width:0;height:0;overflow:visible;pointer-events:none;opacity:0;'
  const bodyStyle = ownerDocument.defaultView?.getComputedStyle(ownerDocument.body)
  if (bodyStyle !== undefined) {
    host.style.font = bodyStyle.font
    host.style.lineHeight = bodyStyle.lineHeight
    host.style.letterSpacing = bodyStyle.letterSpacing
    host.style.color = bodyStyle.color
  }
  ownerDocument.documentElement.append(host)
  MEASURE_SANDBOXES.set(ownerDocument, host)
  return host
}

/** Remove clone-only identities and network-loading embeds from a measurement probe. */
function sanitizeMeasureProbe(probe: HTMLElement, ownerDocument: Document, live: readonly HTMLElement[]): void {
  probe.removeAttribute('id')
  for (const element of [probe, ...probe.querySelectorAll<HTMLElement>('[id]')]) element.removeAttribute('id')
  probe.querySelectorAll<HTMLElement>('iframe,video,audio').forEach((element, index) => {
    const replacement = ownerDocument.createElement('span')
    replacement.setAttribute('style', element.getAttribute('style') ?? '')
    replacement.setAttribute('class', element.getAttribute('class') ?? '')
    replacement.style.display = 'inline-block'
    const box = live[index]?.getBoundingClientRect() ?? element.getBoundingClientRect()
    replacement.style.width = `${box.width}px`
    replacement.style.height = `${box.height}px`
    element.replaceWith(replacement)
  })
}

interface Surface {
  content: SurfaceContent
  /** `content.owner` with its callback markers replaced by queueing functions; kept so their identity is stable across renders. */
  owner: Record<string, unknown>
  container: HTMLElement
  dispose: () => void
}

/** One owner callback a plugin entry called, waiting for GPUI to take it. */
export interface CallbackCall { surface: string; name: string; args: unknown[] }

/** Most calls held for GPUI between two takes; older ones are dropped. */
const CALLBACK_QUEUE_LIMIT = 64

/** Whether `value` is a callback marker: `{ $callback: name }` standing for an owner function GPUI handles. */
function isCallbackMarker(value: unknown): value is { $callback: string } {
  return typeof value === 'object' && value !== null && !Array.isArray(value)
    && Object.keys(value).length === 1 && typeof (value as { $callback?: unknown }).$callback === 'string'
}

/** `args` as JSON values; events and other non-serializable arguments become null. */
function jsonArgs(args: unknown[]): unknown[] {
  return args.map((arg): unknown => {
    try {
      const text = JSON.stringify(arg) as string | undefined
      return JSON.parse(text ?? 'null')
    } catch {
      return null
    }
  })
}

/** Nearest ancestor that generates a box (`display: contents` elements do not). */
function layoutParent(element: Element): Element | null {
  let parent = element.parentElement
  while (parent !== null && parent.ownerDocument.defaultView?.getComputedStyle(parent).display === 'contents') parent = parent.parentElement
  return parent
}

/** Structural face of the right-sidebar tab registry the guide navigator consults. */
interface SidebarRightTabsFace {
  get?(kind: string): { readonly id: string } | undefined
  candidates?(address: string): readonly { readonly id: string; readonly kind: string }[]
}

/** Tab navigation the mirror forwards to GPUI instead of the hidden product layout. */
interface TabNavigator {
  openTab: (kind: string, options: unknown) => void
  openResource: (address: string, options: unknown) => void
  close: () => void
}

/**
 * Hook context for one GPUI-hosted plugin tab: the right sidebar's tab
 * information hooks read a single-pane layout holding just this tab, expanded
 * and active. Navigation is the tab's own key; navigation actions are forwarded
 * to GPUI, which owns the visible sidebar layout.
 */
function tabHookContext(key: string, title: boolean, signal: AbortSignal, navigator?: TabNavigator, kind = key): Record<string, unknown> {
  const tabId = `gpui:${key}`
  const layout = {
    nodes: { 'gpui-pane': { kind: 'pane', id: 'gpui-pane', tabs: [tabId], activeTabId: tabId, host: 'dock' } },
    tabs: { [tabId]: { id: tabId, kind, contentId: kind, title: kind } },
    rootId: 'gpui-pane',
    floats: [],
    activePaneId: 'gpui-pane',
    expanded: true,
    mode: 'docked',
  }
  const state = { bySession: new Proxy({}, { get: () => ({ layout }) }) }
  const navigation = { address: kind, params: undefined, revision: 0 }
  const unavailable = (operation: string) => (): void => {
    console.warn(`plugin bridge: tab action ${operation} is not available in the GPUI dock`)
  }
  return {
    shortcuts: [],
    tabId,
    title,
    fullscreen: false,
    active: true,
    signal,
    actions: {
      bindCommands: () => () => {},
      openResource: navigator?.openResource ?? unavailable('openResource'),
      openTab: navigator?.openTab ?? unavailable('openTab'),
      close: navigator?.close ?? unavailable('close'),
    },
    useStore: (select: (value: typeof state) => unknown) => select(state),
    useTabNavigation: () => navigation,
  }
}

/** Slots whose frames GPUI sizes from the measured content height. */
const CONTENT_HEIGHT_SLOTS = new Set<MappedSlot>([
  'conversation.session.panel.section',
  'plugins.bundle.activation',
  'plugins.bundle.config',
  'plugins.row.config',
  'plugins.detail.actions',
  'plugins.detail.badge',
  'plugins.detail.section',
  'plugins.item',
  'shell.bottom',
  'conversation.input.dock',
])

/**
 * Layout of one surface's root element. List slots lay their entries out in a
 * row, as the original header and overlay seats do. Inline roots align to the
 * top: on the baseline, the line box's descender overflows the measured frame
 * and the frame grows scrollbars that clip it.
 */
function surfaceStyle(content: SurfaceContent): CSSProperties {
  if (content.kind !== 'slot') return { height: '100%' }
  if (OVERLAY_SLOTS.has(content.slot)) return { display: 'contents' }
  if (content.slot === 'conversation.session.header.utilities') {
    return { display: 'inline-flex', alignItems: 'center', gap: '4px', height: '100%', verticalAlign: 'top' }
  }
  // Composer tool-row seats lay their entries out like `.standardControls`; GPUI sizes the seat from the measured width.
  if (COMPOSER_ROW_SLOTS.has(content.slot)) {
    return { display: 'inline-flex', alignItems: 'center', gap: '12px', height: '100%', whiteSpace: 'nowrap', verticalAlign: 'top' }
  }
  // The brand name occupant owns its width; GPUI sizes the seat from the measured width.
  if (content.slot === 'sidebar.brand.name') {
    return { display: 'inline-flex', alignItems: 'center', height: '100%', whiteSpace: 'nowrap', verticalAlign: 'top' }
  }
  // Footer actions are a natural-height row. The oracle's collapsed
  // `.footerActions` is auto-width and centered in the rail; wide uses the
  // full sidebar foot.
  if (content.slot === 'sidebar.footer.action') {
    return content.owner?.wide === false
      ? { display: 'flex', justifyContent: 'center', width: 'auto', verticalAlign: 'top' }
      : { display: 'flex', width: '100%', verticalAlign: 'top' }
  }
  return CONTENT_HEIGHT_SLOTS.has(content.slot) ? {} : { height: '100%' }
}

/** Hidden runtime element the tab title components render into, to read their text. */
function titleElement(): HTMLElement {
  let element = document.getElementById('dsh-plugin-titles')
  if (element === null) {
    element = document.createElement('div')
    element.id = 'dsh-plugin-titles'
    element.setAttribute('aria-hidden', 'true')
    // Hidden like the product UI host, without `visibility:hidden`, which would
    // blank surface SVGs that reference this copy's ids.
    element.inert = true
    element.style.cssText = 'position:fixed;left:-10000px;top:0;opacity:0;pointer-events:none;white-space:nowrap'
    document.body.append(element)
  }
  return element
}

/** Text the title entry `key` rendered, when it rendered any. */
function renderedTitle(key: string): string | undefined {
  for (const span of titleElement().children) {
    if (span.getAttribute('data-title-key') !== key) continue
    const text = span.textContent.trim()
    // A title that only echoes the tab record's title shows the key, which is no label.
    return text === '' || text === key ? undefined : text
  }
  return undefined
}

/** Slots whose entries float over the whole window. */
/** Owner props of a Conversation View shown alone in a GPUI frame: no inspector and no focus requests. */
function viewOwner(): Record<string, unknown> {
  return { inspectCall: undefined, viewRequest: null, openView: () => {}, completeViewRequest: () => {} }
}

const OVERLAY_SLOTS: ReadonlySet<MappedSlot> = new Set(['shell.overlay', 'conversation.input.overlay'])

/** Composer tool-row seats: their entries line up as in the original's `.standardControls` row. */
const COMPOSER_ROW_SLOTS: ReadonlySet<MappedSlot> = new Set(['conversation.input.left', 'conversation.input.right', 'conversation.input.activity'])

/** Composer seats whose entries may restyle the composer through its data-attribute anchors. */
const COMPOSER_SLOTS: ReadonlySet<MappedSlot> = new Set([...COMPOSER_ROW_SLOTS, 'conversation.input.dock'])

/** Seats whose native width is the content's intrinsic width rather than a region width. */
const INTRINSIC_WIDTH_SLOTS: ReadonlySet<MappedSlot> = new Set([
  ...COMPOSER_ROW_SLOTS,
  'conversation.session.header.utilities',
  'sidebar.brand.name',
  'plugins.detail.actions',
  'plugins.detail.badge',
])

/** Composer text layout a plugin stylesheet computes on the anchor stand-ins. */
export interface ComposerStyle {
  /** Computed `--dsh-composer-text-max-height` of the seat, as CSS text (`336px`, `70vh`). */
  textMaxHeight: string
  /** Computed `min-height` of the text scrollport, in CSS pixels. */
  scrollMinHeight: number
  /** Computed `min-height` of the editable host, in CSS pixels. */
  inputMinHeight: number
}

/**
 * Off-screen stand-ins for the original composer's data-attribute anchors
 * (`data-conversation-scroll` > `data-composer-seat` > `data-input-scroll`,
 * `data-composer-input`) in the runtime document, where composer plugin code
 * runs, so its selectors and stylesheets find them; GPUI applies the layout
 * they compute to its own composer.
 */
function composerAnchors(): HTMLElement {
  let scroll = document.getElementById('dsh-composer-anchors')
  if (scroll !== null) return scroll
  scroll = document.createElement('div')
  scroll.id = 'dsh-composer-anchors'
  scroll.setAttribute('aria-hidden', 'true')
  scroll.setAttribute('data-conversation-scroll', '')
  scroll.style.cssText = 'position:fixed;left:-10000px;top:0;width:1px;visibility:hidden'
  const seat = document.createElement('div')
  seat.setAttribute('data-composer-seat', '')
  // The original seat's `--dsh-composer-text-max-height`.
  seat.style.setProperty('--dsh-composer-text-max-height', '336px')
  const input = document.createElement('div')
  input.setAttribute('data-input-scroll', '')
  const editor = document.createElement('div')
  editor.setAttribute('data-composer-input', '')
  seat.append(input, editor)
  scroll.append(seat)
  document.body.append(scroll)
  return scroll
}

/** Composer text layout the anchor stand-ins compute now. */
function composerStyle(): ComposerStyle {
  const scroll = composerAnchors()
  const view = scroll.ownerDocument.defaultView
  const computed = (selector: string): CSSStyleDeclaration | undefined => {
    const element = scroll.querySelector(selector)
    return element === null ? undefined : view?.getComputedStyle(element)
  }
  const pixels = (value: string | undefined): number => {
    const parsed = Number.parseFloat(value ?? '')
    return Number.isFinite(parsed) ? parsed : 0
  }
  return {
    textMaxHeight: computed('[data-composer-seat]')?.getPropertyValue('--dsh-composer-text-max-height').trim() ?? '',
    scrollMinHeight: pixels(computed('[data-input-scroll]')?.minHeight),
    inputMinHeight: pixels(computed('[data-composer-input]')?.minHeight),
  }
}

/**
 * `owner` with every callback marker `{ $callback: name }` replaced by a
 * function that reports `name` and its JSON arguments to `call`.
 */
export function resolveCallbacks(owner: Record<string, unknown>, call: (name: string, args: unknown[]) => void): Record<string, unknown> {
  const resolve = (value: unknown): unknown => {
    if (isCallbackMarker(value)) {
      const name = value.$callback
      return (...args: unknown[]) => { call(name, jsonArgs(args)) }
    }
    if (Array.isArray(value)) return value.map(resolve)
    if (typeof value === 'object' && value !== null) return Object.fromEntries(Object.entries(value).map(([key, item]) => [key, resolve(item)]))
    return value
  }
  return resolve(owner) as Record<string, unknown>
}

function ensureSharedSurfaceStyle(): void {
  if (document.getElementById('dsh-plugin-shared-surface-style') !== null) return
  const style = document.createElement('style')
  style.id = 'dsh-plugin-shared-surface-style'
  style.textContent = '.dsh-plugin-shared-surface{position:fixed;overflow:visible}'
  document.head.append(style)
}

function placeSharedSeat(container: HTMLElement, seat: SharedSeat): void {
  container.style.left = `${seat.x}px`
  container.style.top = `${seat.y}px`
  container.style.width = `${seat.width}px`
  container.style.height = `${seat.height}px`
  container.style.opacity = seat.visible === false ? '0' : '1'
}

function contentProps(content: SurfaceContent): Record<string, unknown> | undefined {
  if (content.kind === 'slot') return content.owner
  if (content.kind === 'factory') return content.props
  return undefined
}

/** Runtime state for every attached surface and the mirror twins. */
export class SurfaceHost {
  private readonly surfaces = new Map<string, Surface>()
  private readonly twins = new Map<MappedSlot, (() => void)[]>()
  private readonly listeners = new Set<() => void>()
  private readonly calls: CallbackCall[] = []
  private version = 0
  /** Never aborted: GPUI-hosted tabs live as long as the runtime page. */
  private readonly lifetime = new AbortController()
  /** Session the session-scoped twins inject. */
  session: string | undefined

  constructor(private readonly ctx: Context, private readonly locate: (id: string) => HTMLIFrameElement | null) {}

  private get slots(): SlotsFace {
    return this.ctx.get('slots') as never
  }

  /** Re-render every attached surface. */
  refresh(): void {
    this.bump()
  }

  private reportCallback(surface: string, name: string, args: unknown[]): void {
    if (this.calls.length >= CALLBACK_QUEUE_LIMIT) this.calls.shift()
    this.calls.push({ surface, name, args: jsonArgs(args) })
  }

  /**
   * `owner` with every callback marker replaced by a function that queues the
   * call for GPUI. Only the names the owner itself issued become functions, so
   * GPUI receives no call it did not hand out.
   */
  private resolveOwner(id: string, owner: Record<string, unknown> | undefined): Record<string, unknown> {
    return resolveCallbacks(owner ?? {}, (name, args) => { this.reportCallback(id, name, args) })
  }

  private sidebarTabs(): SidebarRightTabsFace | undefined {
    return this.ctx.get('sidebarRightTabs') as SidebarRightTabsFace | undefined
  }

  /** Navigator for one surface: report the visible operation and the implementation the hidden registry selects. */
  private tabNavigator(surface: string): TabNavigator {
    return {
      openTab: (kind, options) => {
        const providerId = this.sidebarTabs()?.get?.(kind)?.id
        this.reportCallback(surface, 'sidebar.openTab', [{ kind, providerId, options }])
      },
      openResource: (address, options) => {
        const claim = typeof address === 'string' ? this.sidebarTabs()?.candidates?.(address)[0] : undefined
        this.reportCallback(surface, 'sidebar.openResource', [{ address, kind: claim?.kind, providerId: claim?.id, options }])
      },
      close: () => {
        this.reportCallback(surface, 'sidebar.close', [])
      },
    }
  }

  /** Owner callbacks called since the last take, oldest first. */
  takeCallbacks(): CallbackCall[] {
    return this.calls.splice(0)
  }

  private bump(): void {
    this.version++
    for (const listener of this.listeners) listener()
  }

  /** Re-register the twins of `slot`; `include` overrides the third-party filter for split-ownership slots. */
  syncTwins(slot: MappedSlot, include?: (entry: Stored) => boolean): void {
    if (this.ctx.get('slots') === undefined) return
    for (const dispose of this.twins.get(slot) ?? []) dispose()
    const disposers: (() => void)[] = []
    for (const entry of this.slots.entries(slot)) {
      if (!(include?.(entry) ?? isBridged(slot, entry))) continue
      const inject = entry.inject
      const options = {
        name: mirrorKey(slot),
        ...entry.options.key === undefined ? {} : { key: entry.options.key },
        ...entry.options.id === undefined ? {} : { id: entry.options.id },
        ...entry.options.order === undefined ? {} : { order: entry.options.order },
        ...entry.options.priority === undefined ? {} : { priority: entry.options.priority },
        ...entry.options.label === undefined ? {} : { label: entry.options.label },
        ...entry.select === undefined ? {} : { select: entry.select },
        ...entry.children === undefined ? {} : { children: entry.children },
        ...entry.store === undefined ? {} : { store: entry.store },
        ...entry.locale === undefined ? {} : { locale: entry.locale },
        registrant: BRIDGE_REGISTRANT,
        ...inject === undefined ? {} : {
          inject: (...args: unknown[]) => (inject as (...args: unknown[]) => Record<string, unknown>)(...args),
        },
      }
      try {
        disposers.push(this.slots.register(options, entry.component))
      } catch (error) {
        console.error(`plugin bridge: mirroring ${slot} entry failed`, error)
      }
    }
    this.twins.set(slot, disposers)
    this.bump()
  }

  /** Third-party registrations of every mapped slot. */
  catalog(): SlotRow[] {
    const rows: SlotRow[] = []
    for (const slot of Object.keys(MAPPED_SLOTS) as MappedSlot[]) {
      for (const entry of this.slots.entries(slot)) {
        if (!isBridged(slot, entry)) continue
        const label = typeof entry.options.label === 'function'
          ? entry.options.label()
          : entry.options.label ?? (slot === 'sidebar.right.pane.tab' && entry.options.key !== undefined ? renderedTitle(entry.options.key) : undefined)
        rows.push({
          slot,
          order: entry.options.order ?? 0,
          ...entry.options.key === undefined ? {} : { key: entry.options.key },
          ...entry.options.id === undefined ? {} : { id: entry.options.id },
          ...label === undefined ? {} : { label },
          ...entry.module === undefined ? {} : { module: entry.module },
        })
      }
    }
    return rows
  }

  /**
   * Third-party registrations of the slots GPUI does not host, with the reason.
   * An injection into a slot that no loaded owner declares never registers, so
   * it is not listed.
   */
  unhosted(): UnhostedRow[] {
    const rows: UnhostedRow[] = []
    for (const [slot, reason] of Object.entries(UNHOSTED_SLOTS)) {
      for (const entry of this.slots.entries(slot)) {
        if (!isThirdParty(entry)) continue
        rows.push({
          slot,
          unhosted: reason,
          ...entry.options.key === undefined ? {} : { key: entry.options.key },
          ...entry.options.id === undefined ? {} : { id: entry.options.id },
          ...entry.module === undefined ? {} : { module: entry.module },
        })
      }
    }
    return rows
  }

  /**
   * Show `content` in the GPUI frame `[data-plugin-surface="id"]`.
   * @returns false when that frame is not ready.
   */
  attach(id: string, content: SurfaceContent): boolean {
    const current = this.surfaces.get(id)
    if (current !== undefined && JSON.stringify(current.content) === JSON.stringify(content)) return true
    const frame = this.locate(id)
    const target = frame?.contentDocument
    // The frame's initial about:blank document inherits the GPUI page's policy and is replaced on load.
    if (target === null || target === undefined || !target.URL.endsWith('/plugin-surface.html')
      || target.readyState !== 'complete' || (target.body as HTMLElement | null) === null) return false
    current?.dispose()
    let container = target.getElementById('dsh-plugin-surface')
    if (container === null) {
      container = target.createElement('div')
      container.id = 'dsh-plugin-surface'
      target.body.append(container)
    }
    if (content.kind === 'slot' && COMPOSER_SLOTS.has(content.slot)) composerAnchors()
    this.surfaces.set(id, {
      content,
      owner: this.resolveOwner(id, contentProps(content)),
      container,
      dispose: mirrorDocument(document, target, frame ?? undefined),
    })
    this.bump()
    return true
  }

  /** Stop showing anything in frame `id`. */
  detach(id: string): void {
    const surface = this.surfaces.get(id)
    if (surface === undefined) return
    surface.dispose()
    this.surfaces.delete(id)
    this.bump()
  }

  /**
   * Show `content` at GPUI's window-relative `seat` inside this runtime's own
   * document. This is the shared-overlay counterpart of `attach`: no frame,
   * no second WebKit process, and no stylesheet mirroring.
   */
  attachShared(id: string, content: SurfaceContent, seat: SharedSeat): boolean {
    const current = this.surfaces.get(id)
    if (current !== undefined && JSON.stringify(current.content) === JSON.stringify(content)) {
      placeSharedSeat(current.container, seat)
      return true
    }
    current?.dispose()
    const container = document.createElement('div')
    container.className = 'dsh-plugin-shared-surface'
    container.setAttribute('data-plugin-shared-surface', id)
    container.setAttribute('data-plugin-hit', content.kind === 'slot' && OVERLAY_SLOTS.has(content.slot) ? 'dom' : 'seat')
    document.body.append(container)
    ensureSharedSurfaceStyle()
    placeSharedSeat(container, seat)
    if (content.kind === 'slot' && COMPOSER_SLOTS.has(content.slot)) composerAnchors()
    this.surfaces.set(id, {
      content,
      owner: this.resolveOwner(id, contentProps(content)),
      container,
      dispose: () => { container.remove() },
    })
    this.bump()
    return true
  }

  /** Content size of frame `id` in CSS pixels, or undefined before attachment. */
  measure(id: string): SurfaceSize | undefined {
    const surface = this.surfaces.get(id)
    if (surface === undefined) return undefined
    const origin = surface.container.getBoundingClientRect()

    // Measure a cloned, unconstrained probe rather than the live frame. In the
    // live frame a `width: 100%` or block root is circular evidence: a seat
    // seeded too small would measure its own clipping rectangle forever. The
    // probe keeps region-width seats at the frame width, lets intrinsic-width
    // seats shrink-to-fit, and gives height its natural max-content size.
    const probe = surface.container.cloneNode(true) as HTMLElement
    probe.removeAttribute('id')
    probe.setAttribute('aria-hidden', 'true')
    probe.style.cssText += ';position:fixed;left:-10000px;top:0;margin:0;overflow:visible;height:max-content;min-height:0;max-height:none;opacity:0;pointer-events:none;box-sizing:border-box;'
    if (surface.content.kind === 'slot' && INTRINSIC_WIDTH_SLOTS.has(surface.content.slot)) {
      probe.style.width = 'max-content'
      probe.style.minWidth = '0'
      probe.style.maxWidth = 'none'
    } else {
      probe.style.width = `${surface.container.clientWidth}px`
    }
    const ownerDocument = surface.container.ownerDocument
    const liveEmbeds = [...surface.container.querySelectorAll<HTMLElement>('iframe,video,audio')]
    sanitizeMeasureProbe(probe, ownerDocument, liveEmbeds)
    const measureElements = [probe, ...probe.querySelectorAll<HTMLElement>('*')]
    // Percentage heights in the clone resolve against the measurement box and
    // circularly reproduce the seed frame. Intrinsic measurement needs the
    // content height beneath those seat-filling roots.
    const percentTied = (value: string): boolean => value.includes('%')
    for (const element of measureElements) {
      if (element.style.height.endsWith('%')) element.style.height = 'auto'
      // Percentage caps resolve against the seed frame, so they can otherwise
      // measure their own circular fixed point rather than the content.
      if (percentTied(element.style.maxHeight)) element.style.maxHeight = 'none'
      if (percentTied(element.style.minHeight)) element.style.minHeight = '0'
      if (percentTied(element.style.maxWidth)) element.style.maxWidth = 'none'
      if (percentTied(element.style.minWidth)) element.style.minWidth = '0'
    }
    measureSandbox(ownerDocument).append(probe)
    const restoreRules = relaxPercentageRuleConstraints(ownerDocument, measureElements)
    let width = 0
    let height = 0
    try {
      width = probe.scrollWidth
      height = probe.scrollHeight
      const probeRect = probe.getBoundingClientRect()
      for (const element of measureElements) {
        const rect = element.getBoundingClientRect()
        const style = ownerDocument.defaultView?.getComputedStyle(element)
        if (rect.width === 0 || rect.height === 0 || style?.visibility === 'hidden') continue
        width = Math.max(width, rect.right - probeRect.left)
        height = Math.max(height, rect.bottom - probeRect.top)
      }
    } finally {
      restoreRules()
      probe.remove()
    }

    // Hit-test rectangles describe what is actually painted in the live,
    // constrained frame, so they are read only after the probe is gone.
    const rects: { x: number; y: number; width: number; height: number }[] = []
    for (const element of surface.container.querySelectorAll('*')) {
      const box = element.getBoundingClientRect()
      const rect = {
        x: box.x - origin.x,
        y: box.y - origin.y,
        width: box.width,
        height: box.height,
        right: box.right - origin.x,
        bottom: box.bottom - origin.y,
      }
      const style = element.ownerDocument.defaultView?.getComputedStyle(element)
      if (rect.width === 0 || rect.height === 0 || style?.visibility === 'hidden') continue
      if (style?.position === 'fixed' || style?.position === 'absolute' || layoutParent(element) === surface.container) {
        rects.push({ x: rect.x, y: rect.y, width: rect.width, height: rect.height })
      }
    }
    const composer = surface.content.kind === 'slot' && COMPOSER_SLOTS.has(surface.content.slot) ? { composer: composerStyle() } : {}
    return { width: Math.ceil(width), height: Math.ceil(height), rects, ...composer }
  }

  /**
   * Show `content` in the runtime document itself. Native GPUI surfaces are
   * separate web views, so each one boots this runtime standalone and renders
   * its own single surface here.
   */
  attachSelf(content: SurfaceContent): boolean {
    const id = 'self'
    const current = this.surfaces.get(id)
    if (current !== undefined && JSON.stringify(current.content) === JSON.stringify(content)) return true
    current?.dispose()
    let container = document.getElementById('dsh-plugin-surface')
    if (container === null) {
      container = document.createElement('div')
      container.id = 'dsh-plugin-surface'
      document.body.append(container)
      // The GPUI window paints the seat's background beneath this web view. A sheet,
      // not inline style: the theme rewrites the root elements' inline styles.
      const transparent = document.createElement('style')
      transparent.textContent = 'html, html body { background: transparent; margin: 0; overflow: hidden; } #dsh-plugin-surface { box-sizing: border-box; overflow: hidden; }'
      document.head.append(transparent)
    }
    if (content.kind === 'slot' && COMPOSER_SLOTS.has(content.slot)) composerAnchors()
    this.surfaces.set(id, { content, owner: this.resolveOwner(id, contentProps(content)), container, dispose: () => {} })
    this.bump()
    return true
  }

  /** Content size and painted rectangles of this document's own surface. */
  measureSelf(): ReturnType<SurfaceHost['measure']> {
    return this.measure('self')
  }

  /** Keys of the third-party `sidebar.right.pane.tab.title` entries. */
  private titleKeys(): string[] {
    return this.slots.entries('sidebar.right.pane.tab.title')
      .filter(entry => isThirdParty(entry))
      .flatMap(entry => entry.options.key === undefined ? [] : [entry.options.key])
  }

  subscribe(listener: () => void): () => void {
    this.listeners.add(listener)
    return () => { this.listeners.delete(listener) }
  }

  /** The guide chain's hook context: the tab-info hook of a lone docked Start tab. */
  private guideTabInfo(navigator?: TabNavigator): unknown {
    // The factory reads only `sessionId` from the standard props.
    return tabInfoFactory({ sessionId: this.session ?? '' } as never, tabHookContext('guide', false, this.lifetime.signal, navigator) as never)
  }

  /** The outlet component: portals every attached surface into its frame. */
  /** Reference to the shown Session that session-scoped mirrors render in. */
  sessionReference: object | undefined

  readonly Outlet = ({ renderSlot, renderSlotChain, renderFactorySlot, SessionProvider }: {
    SessionProvider: (props: { session: object; children: ReactNode }) => ReactNode
    renderSlot: (key: string, owner: object, opts?: object) => ReactNode
    renderSlotChain: (key: string, owner: object, opts?: object) => ReactNode
    renderFactorySlot: (name: string, props: object) => ReactNode
  }): ReactNode => {
    useSyncExternalStore(listener => this.subscribe(listener), () => this.version)
    const titles = this.titleKeys().map(key => createElement('span', { key, 'data-title-key': key },
      renderSlot(mirrorKey('sidebar.right.pane.tab.title'), {}, { entryKey: key, hookContext: tabHookContext(key, true, this.lifetime.signal) })))
    // Tab titles are session-scoped, so they render only inside the shown Session.
    const titlesShown = this.sessionReference === undefined
      ? null
      : createElement(SessionProvider, { session: this.sessionReference, children: titles })
    return [createPortal(titlesShown, titleElement(), 'titles'), ...[...this.surfaces].map(([id, surface]) => {
      const { content, owner } = surface
      const body = content.kind === 'settings.section'
        ? renderFactorySlot('settings.section.view', { id: content.id, close: () => { this.detach(id) } })
        : content.kind === 'factory'
          ? renderFactorySlot(content.factory, owner)
          : content.slot === 'sidebar.right.tab.guide'
            ? renderSlotChain(mirrorKey(content.slot), {}, { fallback: null, hookContext: this.guideTabInfo(this.tabNavigator(id)) })
            : renderSlot(mirrorKey(content.slot), content.slot === 'conversation.view' ? viewOwner() : owner, {
              ...content.key === undefined ? {} : { entryKey: content.key },
              ...content.only === undefined ? {} : { only: content.only },
              ...content.slot === 'sidebar.right.pane.tab' && content.key !== undefined
                ? { hookContext: tabHookContext(content.key, false, this.lifetime.signal, this.tabNavigator(id), content.tabKind) }
                : {},
            })
      const style = surfaceStyle(content)
      const scoped = content.kind === 'slot'
        ? SESSION_SLOTS.has(content.slot)
        : content.kind === 'factory' && FACTORY_SLOTS[content.factory].scope === 'session'
      const reference = this.sessionReference
      const shown = !scoped ? body : reference === undefined ? null : createElement(SessionProvider, { session: reference, children: body })
      return createPortal(createElement('div', { className: 'dsh-plugin-surface-root', style }, shown), surface.container, id)
    })]
  }
}

/**
 * Keep `target`'s stylesheets and root/body attributes equal to `source`'s.
 * @returns the disposer that stops mirroring.
 */
export function mirrorDocument(source: Document, target: Document, frame?: HTMLIFrameElement): () => void {
  // A frame whose color scheme differs from its document's gets an opaque backdrop.
  const syncScheme = (): void => {
    if (frame !== undefined) frame.style.colorScheme = source.defaultView?.getComputedStyle(source.documentElement).colorScheme ?? 'normal'
  }
  const copies = new Map<Node, Node>()
  const isSheet = (node: Node): node is HTMLElement =>
    node.nodeName === 'STYLE' || (node.nodeName === 'LINK' && (node as HTMLLinkElement).rel === 'stylesheet')
  const drop = (node: Node): void => {
    const copy = copies.get(node)
    copy?.parentNode?.removeChild(copy)
    copies.delete(node)
  }
  const add = (node: Node): void => {
    if (!isSheet(node) || copies.has(node)) return
    const copy = target.importNode(node, true)
    copies.set(node, copy)
    target.head.append(copy)
  }
  const syncAttributes = (from: Element, to: Element): void => {
    for (const name of to.getAttributeNames()) if (!from.hasAttribute(name)) to.removeAttribute(name)
    for (const name of from.getAttributeNames()) to.setAttribute(name, from.getAttribute(name) ?? '')
  }
  // Icon sprites are body-level `<svg>` elements whose symbols `<use href="#id">` reaches by fragment.
  const sprites = new Map<Element, Element>()
  const syncSprites = (): void => {
    for (const copy of sprites.values()) copy.remove()
    sprites.clear()
    for (const sprite of source.body.children) {
      if (sprite.nodeName.toLowerCase() !== 'svg' || sprite.querySelector('symbol') === null) continue
      const copy = target.importNode(sprite, true)
      sprites.set(sprite, copy)
      target.body.prepend(copy)
    }
  }
  syncSprites()
  const spriteObserver = new MutationObserver(syncSprites)
  spriteObserver.observe(source.body, { childList: true })
  for (const sprite of sprites.keys()) spriteObserver.observe(sprite, { childList: true, subtree: true, attributes: true })
  for (const node of source.head.childNodes) add(node)
  syncAttributes(source.documentElement, target.documentElement)
  syncAttributes(source.body, target.body)
  syncScheme()
  const observer = new MutationObserver((records) => {
    for (const record of records) {
      if (record.type === 'attributes') {
        syncAttributes(source.documentElement, target.documentElement)
        syncAttributes(source.body, target.body)
        syncScheme()
        continue
      }
      for (const node of record.addedNodes) add(node)
      for (const node of record.removedNodes) {
        drop(node)
      }
      // Style text edited in place (CSS-in-JS) re-copies the element.
      if (record.target !== source.head && isSheet(record.target.parentNode ?? record.target)) {
        const sheet = (record.target.parentNode ?? record.target) as HTMLElement
        drop(sheet)
        add(sheet)
      }
    }
  })
  observer.observe(source.head, { childList: true, subtree: true, characterData: true })
  observer.observe(source.documentElement, { attributes: true })
  observer.observe(source.body, { attributes: true })
  return () => {
    observer.disconnect()
    spriteObserver.disconnect()
    for (const copy of sprites.values()) copy.remove()
    for (const copy of copies.values()) copy.parentNode?.removeChild(copy)
    copies.clear()
  }
}
