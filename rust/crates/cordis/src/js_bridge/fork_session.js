// `sessionController.forkSession`: the application stores the child of the cut
// the plugin's planner names, and the child's Agent is composed here, where the
// planner's two hooks can run around the preset mount.
async function forkStep(step, request) {
  const answer = await hostServiceCall(`sessionController/${step}`, request);
  if (answer?.error === undefined) return answer;
  const { code, message, details } = answer.error;
  const RemoteError = (await importPackageFromPlugins('@deepseek-ai/dsh-typert-protocol'))?.RemoteError;
  if (typeof RemoteError === 'function') throw new RemoteError(code, message, details);
  throw Object.assign(new Error(message), { code, details });
}

// What a planner is shown of the source. Its events are read only if asked for.
function forkSourceOf(sessionId, facts) {
  const source = {
    source: facts.source,
    header: deepFreezeJson(facts.header),
    inheritedEventCount: facts.inheritedEventCount,
    persistedEventCount: facts.eventCount,
    cursor: facts.eventCount - 1,
    projections: facts.projections,
    data: {
      async readEvents(from = 0, to = facts.eventCount) {
        const handle = await makeSessionPersistenceProjection().open(sessionId, 'read');
        try {
          return (await handle.read(from, Math.max(0, to - from))).events;
        } finally {
          await handle.close();
        }
      },
    },
    retain: () => source,
    [Symbol.dispose ?? Symbol.for('nodejs.dispose')]() {},
  };
  return source;
}

async function forkSessionForPlugin(sessions, sessionId, plan) {
  const facts = await forkStep('forkSource', { sessionId });
  const chosen = await plan(forkSourceOf(sessionId, facts));
  // A preset that is refused is refused before any child is stored.
  const composition = await sessions.composeAgent(facts.agentPreset ?? undefined);
  const { header, inheritedEventCount } = await forkStep('forkSession', {
    sessionId, cut: chosen.cut, meta: chosen.meta, agentPreset: composition.agentPreset,
  });
  try {
    bornWithoutDepth.add(header.id);
    await composedAgentHandle({ id: header.id, header, stored: true, new: true }, {
      inheritedEventCount,
      agentOptions: sessions.agentOptions(),
      async setup(agentCtx, agent) {
        await chosen.beforePresetMount?.(agentCtx, agent);
        await composition.setup?.(agentCtx, agent);
        await chosen.afterPresetMount?.(agentCtx, agent);
      },
    }, undefined);
  } catch (error) {
    // As in the original, the stored child stays.
    const message = `failed to fork session "${sessionId}": ${String(error)}`;
    const RemoteError = (await importPackageFromPlugins('@deepseek-ai/dsh-typert-protocol'))?.RemoteError;
    throw typeof RemoteError === 'function' ? new RemoteError('gateway/internal', message, {}) : new Error(message);
  }
  return await forkStep('forkPublish', { sessionId, childId: header.id });
}
