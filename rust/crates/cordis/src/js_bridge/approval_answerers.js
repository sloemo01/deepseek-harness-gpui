// Asks the listeners of the plugins the person allowed to answer approvals.
// The Host names their rows; no other listener learns of the request. As in
// the original, listeners registered with `prepend` come before the person's
// card and the others after it, so the Host asks twice, around its own chain.
// What a listener gives back only counts when it is a decision. Anything else,
// and a failure, leaves the request to whoever is next.
const APPROVAL_DECISIONS = new Set(['allowed-once', 'rejected', 'cancelled']);

async function answerApproval({ agentId, rows, beforePerson, ...facts }, _fallback, signal) {
  ensureMirrorHydration();
  if (!agentMirror.has(agentId)) await mirrorHydration;
  await catchUpMirror(agentId);
  const agent = mirrorAgent(agentId);
  const receiver = agentEventReceiver(agent);
  const request = { agent, ...facts, signal };
  const hooks = (lifecycleListeners.get('approval/request') ?? []).filter((hook) =>
    hook.activation?.active && rows.includes(hook.activation.row) && Boolean(hook.prepend) === beforePerson
      && (hook.global || receiver[CORDIS_FILTER_SYMBOL](hook.ctx)));
  const ask = async (index) => {
    const hook = hooks[index];
    if (hook === undefined) return { outcome: await hostInvoke('approval', 'next', {}) };
    let rest;
    const next = () => {
      if (rest !== undefined) throw new Error('next() called multiple times');
      rest = ask(index + 1);
      rest.catch(() => undefined);
      return rest.then(({ outcome }) => outcome);
    };
    let outcome;
    try {
      outcome = await listenerCallbackContext.run(true, () => activationContext.run(hook.activation, () =>
        Reflect.apply(hook.callback, receiver, [request, next])));
    } catch (error) {
      writeErr('a plugin failed to answer an approval request:', error);
    }
    const later = rest === undefined ? undefined : await rest;
    // A listener that hands on what `next()` gave it decided nothing itself.
    if (APPROVAL_DECISIONS.has(outcome) && outcome !== later?.outcome) return { outcome, row: hook.activation.row };
    return later ?? ask(index + 1);
  };
  return hooks.length === 0 ? null : ask(0);
}
