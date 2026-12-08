/**
 * Slots the GPUI plugin runtime mirrors for GPUI-hosted surfaces.
 * @module apps/web/tests/gpui-bridge-surfaces.spec
 */
import { describe, expect, it } from 'vitest'
import { CLIENT_SLOT_API } from '@deepseek-ai/dsh-cordis-client-runner/src/client/slot-catalog.ts'
import { FACTORY_SLOTS, MAPPED_SLOTS, UNHOSTED_SLOTS, isBridged, mirrorChildren, mirrorKey, resolveCallbacks } from '../src/gpui-bridge-surfaces.ts'

describe('GPUI bridge mapped slots', () => {
  it('mirrors the Models footer so provider sign-in cards reach the GPUI Models section', () => {
    expect(MAPPED_SLOTS['settings.models.footer']).toBe('list')
    expect(mirrorChildren()[mirrorKey('settings.models.footer')]).toEqual({ kind: 'list', scope: 'root' })
  })

  it('mirrors the shell bottom row as a root-scoped single slot', () => {
    expect(mirrorChildren()[mirrorKey('shell.bottom')]).toEqual({ kind: 'single', scope: 'root' })
  })

  it('mirrors sidebar footer actions as a root-scoped list', () => {
    expect(mirrorChildren()[mirrorKey('sidebar.footer.action')]).toEqual({ kind: 'list', scope: 'root' })
  })

  it('maps every client catalog slot or names why GPUI does not host it', () => {
    const accounted = new Set([...Object.keys(MAPPED_SLOTS), 'settings.section', ...Object.keys(UNHOSTED_SLOTS)])
    expect(CLIENT_SLOT_API.map(entry => entry.key).filter(key => !accounted.has(key))).toEqual([])
    for (const entry of CLIENT_SLOT_API) {
      if (entry.key in MAPPED_SLOTS) expect(UNHOSTED_SLOTS[entry.key]).toBeUndefined()
      if (entry.kind === 'hoc') expect(UNHOSTED_SLOTS[entry.key]).toBe('wrapper')
    }
  })

  it('mirrors the composer input row and dock as session-scoped seats', () => {
    expect(mirrorChildren()[mirrorKey('conversation.input.left')]).toEqual({ kind: 'list', scope: 'session' })
    expect(mirrorChildren()[mirrorKey('conversation.input.right')]).toEqual({ kind: 'list', scope: 'session' })
    expect(mirrorChildren()[mirrorKey('conversation.input.activity')]).toEqual({ kind: 'single', scope: 'session' })
    expect(mirrorChildren()[mirrorKey('conversation.input.dock')]).toEqual({ kind: 'list', scope: 'session' })
  })

  it('leaves product dock entries GPUI draws natively out of the mirror', () => {
    expect(isBridged('conversation.input.dock', { options: { id: 'todo' } })).toBe(false)
    expect(isBridged('conversation.input.dock', { options: { id: 'queue' } })).toBe(false)
    expect(isBridged('conversation.input.dock', { options: { id: 'forge-panel.worktree' }, module: 'dyn/forge-panel' })).toBe(true)
    expect(isBridged('conversation.input.right', { options: { id: 'todo' } })).toBe(false)
    expect(isBridged('conversation.input.right', { options: { id: 'todo' }, registrant: 'dyn/dock-tools' })).toBe(true)
    expect(isBridged('conversation.input.right', { options: { id: 'composer-expand' }, module: 'dsh-composer-expand' })).toBe(true)
    expect(isBridged('conversation.input.right', { options: { id: 'composer-expand' }, registrant: 'WB' })).toBe(false)
    expect(isBridged('conversation.input.right', { options: {}, module: '@deepseek-ai/dsh-client-ui-conversation' })).toBe(false)
    expect(isBridged('sidebar.brand.name', { options: {}, registrant: 'WB' })).toBe(false)
    expect(isBridged('sidebar.footer.action', { options: { id: 'cordis-panel' }, registrant: 'WB' })).toBe(false)
    expect(isBridged('sidebar.footer.action', { options: { id: 'talk-map' }, module: 'dsh-talk-map' })).toBe(true)
    expect(isBridged('sidebar.right.pane.tab', { options: { key: '@deepseek-ai/dsh-client-ui-plan' }, registrant: 'WB' })).toBe(false)
    expect(isBridged('sidebar.right.pane.tab', { options: { key: 'dsh-better-sidebar:files' }, module: 'dsh-better-sidebar' })).toBe(true)
  })

  it('lists only slots the client catalog declares as unhosted', () => {
    const declared = new Set(CLIENT_SLOT_API.map(entry => entry.key))
    expect(Object.keys(UNHOSTED_SLOTS).filter(key => !declared.has(key))).toEqual([])
  })

  it('catalogues the six oracle surfaces the bridge previously omitted', () => {
    expect(Object.keys(FACTORY_SLOTS).sort()).toEqual([
      'conversation.approval.card',
      'conversation.chat.user.content',
      'conversation.content',
      'conversation.user.text',
      'settings.section.view',
      'workspace.picker',
    ])
    expect(FACTORY_SLOTS['settings.section.view'].hosted).toBe(true)
    expect(FACTORY_SLOTS['conversation.approval.card'].scope).toBe('session')
    expect(FACTORY_SLOTS['conversation.chat.user.content'].scope).toBe('session')
    expect(FACTORY_SLOTS['conversation.content'].scope).toBe('session-maybe')
  })
})

describe('GPUI bridge owner callbacks', () => {
  it('turns only callback markers into functions that report their name and JSON arguments', () => {
    const calls: [string, unknown[]][] = []
    const owner = resolveCallbacks(
      { packageName: 'pkg', onDismiss: { $callback: 'dismiss' }, nested: { onOpen: { $callback: 'open' } }, plain: { $callback: 1 } },
      (name, args) => { calls.push([name, args]) },
    )
    expect(owner.packageName).toBe('pkg')
    expect(owner.plain).toEqual({ $callback: 1 })
    ;(owner.onDismiss as () => void)()
    const cyclic: Record<string, unknown> = {}
    cyclic.self = cyclic
    ;((owner.nested as { onOpen: (...args: unknown[]) => void }).onOpen)(true, { a: 1 }, cyclic)
    expect(calls).toEqual([['dismiss', []], ['open', [true, { a: 1 }, null]]])
  })
})
