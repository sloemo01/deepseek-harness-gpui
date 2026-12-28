// rc.4 AgentLoop.create returns the Agent, not its disposal handle. The caller's
// Cordis fiber owns the native registration, even if unloaded during creation.
function makeAgentLoopProjection() {
  return {
    __bridgeProjection: 'agentLoop',
    [CORDIS_TRACKER_SYMBOL]: { property: 'ctx' },
    config: {
      maxParallelToolCalls: { get: () => hostServiceCallSync('agentLoop/config', {}) },
    },
    async create(id, options = {}, meta = {}) {
      if (typeof id !== 'string' || !id) throw new TypeError('agent creation requires a session id');
      const route = { ...options };
      checkedAgentOptions(route);
      if (route.subagentDepth !== undefined && (!Number.isSafeInteger(route.subagentDepth)
          || route.subagentDepth < 0 || Object.is(route.subagentDepth, -0))) {
        throw new TypeError('agent subagentDepth must be a non-negative safe integer');
      }
      let closing = false, agent, pending;
      const dispose = this.ctx.effect(() => async () => {
        closing = true;
        const created = await pending?.catch(() => undefined);
        if (!created) return;
        await hostServiceCall('agentLoop/dispose', { lease: created.lease });
        if (agent && agentMirror.get(id) === agent) {
          disposeMirroredAgent(agent);
          agentMirror.delete(id);
          agentFactsById.delete(id);
          inboxMirror.delete(id);
        }
      }, 'agentLoop.create()');
      try {
        pending = hostServiceCall('agentLoop/create', { id, options: route, cwd: meta.cwd });
        const created = await pending;
        if (closing) throw new Error('agent loop caller is no longer active');
        applyAgentFacts(created.agent);
        agent = mirrorAgent(id);
        await announceAgent(agent);
        if (closing) throw new Error('agent loop caller is no longer active');
        return agent;
      } catch (error) {
        if (!closing) await dispose();
        throw error;
      }
    },
  };
}
