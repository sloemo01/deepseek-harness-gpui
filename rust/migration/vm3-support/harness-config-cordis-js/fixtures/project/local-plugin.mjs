export const name = 'fixture-local'
export const inject = ['answer']
export function apply(ctx, config) {
  ctx.provide?.('fixtureLocalApplied', config ?? true)
}
