export const name = 'dsh-tool-parity-probe'
export const inject = ['tools']

const parameters = {
  type: 'object',
  properties: { text: { type: 'string' } },
  required: ['text'],
}
const outputSchema = {
  type: 'object',
  properties: { echoed: { type: 'string' } },
  required: ['echoed'],
}

export function apply(ctx) {
  ctx.tools.register({
    name: 'parity_presentation_meta',
    description: 'Tool-parity probe: echo with durable presentation metadata.',
    parameters,
    output: {
      schema: outputSchema,
      render: (_args, value) => [{ type: 'text', text: value.echoed }],
      presentationMeta: (args, value) => ({
        kind: 'tool-parity-presentation-meta',
        argumentText: args.text,
        echoed: value.echoed,
      }),
    },
    async execute(args) {
      return { echoed: args.text }
    },
  })

  ctx.tools.register({
    name: 'parity_deferred_loading',
    description: 'Tool-parity probe: deferred-loading echo.',
    parameters,
    deferLoading: true,
    output: {
      schema: outputSchema,
      render: (_args, value) => [{ type: 'text', text: value.echoed }],
    },
    async execute(args) {
      return { echoed: args.text }
    },
  })
}
