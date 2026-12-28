// A double of the original's `dsh-typert-loader`, which follows the rows of the
// profile by `internal/plugin` and keeps what it read of a package.
import { readFileSync } from 'node:fs';

export const inject = ['typert', 'loader'];
export async function apply(ctx) {
  const registered = new Map();
  const follow = async (name) => {
    const mounted = () => [...ctx.loader.entries()].some((entry) => entry.options.name === name && entry.fiber !== undefined && !entry.disabled);
    if (!mounted()) {
      const withdraw = registered.get(name);
      registered.delete(name);
      return withdraw?.();
    }
    const root = new URL(`node_modules/${name}/`, ctx.baseUrl);
    let face;
    try { face = JSON.parse(readFileSync(new URL('package.json', root), 'utf8')).exports['./typert']; } catch { /* no package */ }
    if (face === undefined || registered.has(name)) return undefined;
    const { TYPERT } = await import(new URL(face.default ?? face, root).href);
    if (TYPERT?.package !== name) throw new Error(`typert-loader: ${name} exports "./typert" but its module has no TYPERT manifest object`);
    if (mounted() && !registered.has(name)) registered.set(name, ctx.typert.register(TYPERT));
    return undefined;
  };
  ctx.on('internal/plugin', (fiber) => {
    const name = fiber.entry?.options.name;
    if (name !== undefined) queueMicrotask(() => follow(name).catch((error) => { ctx.logger.error(error); }));
  });
  for (const entry of ctx.loader.entries()) await follow(entry.options.name);
}
