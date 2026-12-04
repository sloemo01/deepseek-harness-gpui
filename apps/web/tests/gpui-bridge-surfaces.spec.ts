/**
 * Slots the GPUI plugin runtime mirrors for GPUI-hosted surfaces.
 * @module apps/web/tests/gpui-bridge-surfaces.spec
 */
import { describe, expect, it } from 'vitest'
import { MAPPED_SLOTS, mirrorChildren, mirrorKey } from '../src/gpui-bridge-surfaces.ts'

describe('GPUI bridge mapped slots', () => {
  it('mirrors the Models footer so provider sign-in cards reach the GPUI Models section', () => {
    expect(MAPPED_SLOTS['settings.models.footer']).toBe('list')
    expect(mirrorChildren()[mirrorKey('settings.models.footer')]).toEqual({ kind: 'list', scope: 'root' })
  })
})
