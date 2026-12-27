// The plugin's row outside the realm, which sees the app's own controllers.
export const inject = ['sessionController', 'workspaceController'];
export function apply(ctx) {
  const mine = (request) => request.sessionId?.startsWith('mine');
  ctx.provide('chats', {
    session: { native: ctx.sessionController, routes: {
      async list(original, request, signal) {
        return { items: ['mine', ...(await original(request, signal)).items], signal: signal instanceof AbortSignal };
      },
      rename(original, request) {
        if (request.sessionId === 'mine-gone') throw Object.assign(new Error('gone'), { isDSHRemoteError: true, code: 'mine/gone', details: { at: 1 } });
        if (request.sessionId === 'mine-slow') return new Promise(() => {});
        return mine(request) ? { mine: request.title } : original(request);
      },
      async *control(original, signal) { yield 'mine'; yield* original(signal); },
    } },
    workspace: { native: ctx.workspaceController, routes: {} },
  });
}
