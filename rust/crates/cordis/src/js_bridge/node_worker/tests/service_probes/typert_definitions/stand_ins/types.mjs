// Its row inside the realm of the registry.
export const inject = ['chatTypes'];
export function apply(ctx) { ctx.provide('typert', ctx.chatTypes); }
