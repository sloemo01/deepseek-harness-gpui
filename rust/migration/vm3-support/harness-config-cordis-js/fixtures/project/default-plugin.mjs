export default function fixtureDefault(ctx, config) {
  ctx.provide?.('fixtureDefaultApplied', config ?? true)
}
