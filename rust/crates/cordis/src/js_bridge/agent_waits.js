// `agent/paused` and `agent/resumed` around a question that a plugin, a tool or
// a plan review puts to the person. The Host says them for approvals.

// From 0.4.0 on the questions service says both itself.
function questionsStaySilent(request) {
  return Object(request?.agent) === request?.agent && typeof serviceRegistry.userQuestions?.withPause !== 'function';
}

async function whileAgentWaits({ agent, signal }, ask) {
  const id = crypto.randomUUID();
  const tell = (name, more) => {
    void workerEvents.parallel(agentEventReceiver(agent), name, { agent, id, ...more })
      .catch((error) => console.error(name, error));
  };
  tell('agent/paused');
  try {
    return await ask();
  } finally {
    tell('agent/resumed', signal?.aborted ? { cancelled: true } : {});
  }
}
