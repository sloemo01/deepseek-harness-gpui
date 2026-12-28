// The pending intent belongs to the same controller that runs the next
// accepted pre-step. Neither the session projection nor a worker cache has it.
function makePlanModeProjection(presetScope) {
  function call(method, agent, active) {
    const agentId = agent?.id;
    const facts = agentFactsById.get(agentId);
    if (typeof agentId !== 'string' || agentMirror.get(agentId) !== agent ||
        typeof facts?.scopeKey !== 'string' || !facts.scopeKey) {
      throw new TypeError(`planMode.${method} requires the exact live Agent`);
    }
    if (method === 'set' && typeof active !== 'boolean') {
      throw new TypeError('planMode.set requires a boolean selection');
    }
    // An Agent may be replaced under the same session id. The host validates
    // this incarnation and the calling preset again, including on reads.
    return hostServiceCallSync(`planMode/${method}`, {
      agentId, scopeKey: facts.scopeKey,
      ...(presetScope === undefined ? {} : { presetScope }),
      ...(method === 'set' ? { active } : {}),
    });
  }
  return {
    __bridgeProjection: 'planMode',
    [CORDIS_TRACKER_SYMBOL]: { property: 'ctx' },
    get(agent) { return call('get', agent); },
    set(agent, active) { return call('set', agent, active); },
  };
}
