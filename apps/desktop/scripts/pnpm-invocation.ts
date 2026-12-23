/**
 * Resolve how to invoke pnpm for one nested package command. pnpm exposes its entry through
 * `npm_execpath`: module installs point at a JavaScript cli that node must run, while the
 * standalone distribution is a native executable that node cannot parse.
 * @param entry - `process.env.npm_execpath` of the invoking command.
 * @param args - Arguments passed to pnpm.
 * @returns The executable and argv to spawn.
 */
export function pnpmInvocation(entry: string, args: readonly string[]): { readonly command: string; readonly argv: readonly string[] } {
  if (/\.(?:cjs|mjs|js)$/.test(entry)) return { command: process.execPath, argv: [entry, ...args] }
  return { command: entry, argv: args }
}
