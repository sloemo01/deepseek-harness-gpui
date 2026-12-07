/**
 * Slots the GPUI plugin runtime mirrors for GPUI-hosted surfaces.
 * @module apps/web/tests/gpui-bridge-surfaces.spec
 */
import { describe, expect, it } from 'vitest'
import { CLIENT_SLOT_API } from '@deepseek-ai/dsh-cordis-client-runner/src/client/slot-catalog.ts'
import { MAPPED_SLOTS, UNHOSTED_SLOTS, mirrorChildren, mirrorKey } from '../src/gpui-bridge-surfaces.ts'

describe('GPUI bridge mapped slots', () => {
  it('mirrors the Models footer so provider sign-in cards reach the GPUI Models section', () => {
    expect(MAPPED_SLOTS['settings.models.footer']).toBe('list')
    expect(mirrorChildren()[mirrorKey('settings.models.footer')]).toEqual({ kind: 'list', scope: 'root' })
  })

  it('mirrors the shell bottom row as a root-scoped single slot', () => {
    expect(mirrorChildren()[mirrorKey('shell.bottom')]).toEqual({ kind: 'single', scope: 'root' })
  })

  it('maps every client catalog slot or names why GPUI does not host it', () => {
    const accounted = new Set([...Object.keys(MAPPED_SLOTS), 'settings.section', ...Object.keys(UNHOSTED_SLOTS)])
    expect(CLIENT_SLOT_API.map(entry => entry.key).filter(key => !accounted.has(key))).toEqual([])
    for (const entry of CLIENT_SLOT_API) {
      if (entry.key in MAPPED_SLOTS) expect(UNHOSTED_SLOTS[entry.key]).toBeUndefined()
      if (entry.kind === 'hoc') expect(UNHOSTED_SLOTS[entry.key]).toBe('wrapper')
    }
  })

  it('lists only slots the client catalog declares as unhosted', () => {
    const declared = new Set(CLIENT_SLOT_API.map(entry => entry.key))
    expect(Object.keys(UNHOSTED_SLOTS).filter(key => !declared.has(key))).toEqual([])
  })
})
