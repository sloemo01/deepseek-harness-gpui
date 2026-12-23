import { describe, expect, it } from 'vitest'
import { pnpmInvocation } from '../scripts/pnpm-invocation.ts'

describe('pnpmInvocation', () => {
  it('runs JavaScript cli entries through the node executable', () => {
    const invocation = pnpmInvocation('C:\\tools\\pnpm.cjs', ['run', 'build'])
    expect(invocation.command).toBe(process.execPath)
    expect(invocation.argv).toEqual(['C:\\tools\\pnpm.cjs', 'run', 'build'])
  })

  it.each(['.cjs', '.mjs', '.js'] as const)('recognizes the %s extension as a JavaScript entry', (extension) => {
    expect(pnpmInvocation(`/tools/pnpm${extension}`, []).command).toBe(process.execPath)
  })

  it('spawns the standalone binary distribution directly', () => {
    const invocation = pnpmInvocation('/opt/homebrew/lib/node_modules/pnpm/pnpm', ['run', 'build'])
    expect(invocation.command).toBe('/opt/homebrew/lib/node_modules/pnpm/pnpm')
    expect(invocation.argv).toEqual(['run', 'build'])
  })
})
