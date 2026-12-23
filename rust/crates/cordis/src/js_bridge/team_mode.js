// Select on the native live root, not a possibly incomplete event mirror.
// A pre-step's buffered Session.append cannot make this selection visible now.
async function setTeamMode(agent, enabled, signal) {
  const agentId = agent?.id;
  const facts = agentFactsById.get(agentId);
  if (typeof agentId !== 'string' || agentMirror.get(agentId) !== agent ||
      typeof facts?.scopeKey !== 'string' || !facts.scopeKey) {
    throw Object.assign(new Error('subagent tree access requires the exact live caller'), {
      name: 'SubagentError', code: 'UNAUTHORIZED',
    });
  }
  if (facts.isSubagent || subagentMirror.links.has(agentId)) {
    throw Object.assign(new Error('change Team mode from the root Session'), {
      name: 'TeamError', code: 'TEAM_LEAD_REQUIRED',
    });
  }
  signal?.throwIfAborted();
  if (typeof enabled !== 'boolean') throw new TypeError('expected a boolean Team selection');
  const session = agent.session;
  if (!mirroredSessions.has(session) || session.id !== agentId ||
      session.header.id !== agentId || serviceRegistry.sessions?.get(agentId) !== session) {
    throw new TypeError('agentTeams.setEnabled requires the exact live Session');
  }
  const from = session.events.length - (pluginRecordStates.get(session)?.locals.length ?? 0);
  const result = hostServiceCallSync('agentTeams/setEnabled', {
    agentId, scopeKey: facts.scopeKey, enabled, from,
  });
  session.inheritedEventCount = result.inheritedEventCount;
  applyWireEventsToSession(session, result.events);
  // A retry after a failed flush must flush even when nothing was appended.
  await serviceRegistry.sessions.flush(session);
}

function teamTaskCaller(agent) {
  const scopeKey = agentFactsById.get(agent?.id)?.scopeKey;
  if (agent === undefined || agentMirror.get(agent.id) !== agent || typeof scopeKey !== 'string' || !scopeKey) {
    throw Object.assign(new Error('subagent tree access requires the exact live caller'), {
      name: 'SubagentError', code: 'UNAUTHORIZED',
    });
  }
  return { agentId: agent.id, scopeKey };
}

function teamTaskError(error) {
  if (error.code === 'UNAUTHORIZED') error.name = 'SubagentError';
  else if (typeof error.code === 'string') error.name = 'TeamError';
  return error;
}

function readTeamTasks(member, agent, params) {
  try {
    return hostServiceCallSync(`agentTeams/${member}`, { ...teamTaskCaller(agent), ...params });
  } catch (error) {
    throw teamTaskError(error);
  }
}

async function writeTeamTask(member, agent, request, signal) {
  const caller = teamTaskCaller(agent);
  signal?.throwIfAborted();
  const key = globalThis.crypto.randomUUID();
  const abort = () => hostServiceCallSync('agentTeams/abortTask', { key });
  signal?.addEventListener('abort', abort, { once: true });
  try {
    const task = await hostServiceCall(`agentTeams/${member}`, { ...caller, key, request });
    // The task is in the root's log before the caller goes on.
    await catchUpMirror(subagentMirror.links.get(caller.agentId)?.rootId ?? caller.agentId);
    return task;
  } catch (error) {
    if (error.code === 'ABORTED' && signal?.aborted) throw signal.reason;
    throw teamTaskError(error);
  } finally {
    signal?.removeEventListener('abort', abort);
  }
}

const teamTasks = {
  createTask: (agent, request, signal) => writeTeamTask('createTask', agent, request, signal),
  updateTask: (agent, request, signal) => writeTeamTask('updateTask', agent, request, signal),
  getTask: (agent, id) => readTeamTasks('getTask', agent, { id }),
  listTasks: (agent) => readTeamTasks('listTasks', agent),
};
