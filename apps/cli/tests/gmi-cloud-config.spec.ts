/**
 * The GMI Cloud example stays config-only: the checked-in overlay must parse as
 * one llm-pi-ai patch whose gmi-cloud route the adapter accepts as a
 * serviceable hand-declared OpenAI Chat Completions route serving several
 * models, with its key read from a credential reference rather than written
 * into the file.
 */

import { resolve } from 'node:path'
import { describe, expect, it } from 'vitest'
import { loadOverlayPatches } from '@deepseek-ai/dsh-app-boot'
import { assertServiceable, Config, resolveProfiles, type Options } from '@deepseek-ai/dsh-llm-pi-ai/src/config.ts'

const root = resolve(import.meta.dirname, '../../..')
const overlay = resolve(root, 'apps/cli/config/examples/gmi-cloud.overlay.yml')

describe('GMI Cloud example overlay', () => {
  it('declares one serviceable gmi-cloud route on the llm-pi-ai row', () => {
    const patches = loadOverlayPatches('dsh', overlay)
    expect(patches).toHaveLength(1)
    const patch = patches[0] as { id?: string, config?: Record<string, unknown> }
    expect(patch.id).toBe('llm-pi-ai')

    const options = { providers: Config(patch.config ?? {}).providers.get() } as Options
    expect(() => { assertServiceable(options) }).not.toThrow()

    const route = resolveProfiles(options.providers).get('gmi-cloud')
    expect(route).toMatchObject({
      provider: 'gmi-cloud',
      displayName: 'GMI Cloud',
      api: 'openai-completions',
      baseURL: 'https://api.gmi-serving.com/v1',
    })
    expect(route?.catalogError).toBeUndefined()
    const configured = (patch.config?.['providers'] as Record<string, { models: { id: string }[] }>)['gmi-cloud']!.models
    expect(configured.length).toBeGreaterThan(1)
    expect((route?.piProvider?.getModels() ?? []).map(model => model.id).sort()).toEqual(configured.map(model => model.id).sort())
    expect(route?.apiKeyEnv).toBeDefined()
    expect(JSON.stringify(patch.config)).toContain('"apiKeyEnv":"GMI_API_KEY"')
  })
})
