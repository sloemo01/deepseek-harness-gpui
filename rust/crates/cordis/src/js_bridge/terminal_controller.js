// rc.4 `terminalController`: the terminals shown in the Session's sidebar. The
// Host owns every terminal and serves the `terminal` Remote, so this service
// adds only what plugins call in-process: terminals opened for the Agent, the
// rendered screen and the shell's activity. Handle members that return their
// value directly in rc.4 use the blocking host channel.
const TERMINAL_REMOTE = {
  namespace: 'terminal',
  methods: {
    environment: { params: ['@agent'], sync: true },
    shells: { params: ['@agent'], signal: true },
    list: { params: ['sessionId'], sync: true },
    create: { params: ['@agent', 'request'], signal: true },
    rename: { params: ['@agent', 'id', 'title'] },
    handBack: { params: ['@agent', 'id', 'confirmed'] },
    close: { params: ['@agent', 'id'] },
    watch: { params: ['sessionId'], signal: true, stream: true },
    retain: { params: ['sessionId', 'id'], signal: true, stream: true },
  },
};
const AGENT_TERMINAL_CODES = new Set(['user-control', 'not-running', 'unavailable']);
// A collected handle can no longer be read, so the Host may forget it.
const agentTerminalHandles = new FinalizationRegistry((handle) => {
  void hostServiceCall('terminalController/forget', { handle }).catch(() => undefined);
});
let nextTerminalWait = 1;

function makeTerminalControllerProjection() {
  let AgentTerminalError;
  const failure = (error) => {
    if (AGENT_TERMINAL_CODES.has(error?.code)) {
      if (AgentTerminalError !== undefined) return new AgentTerminalError(error.code, error.message);
      error.name = 'AgentTerminalError';
    } else if (typeof error?.code === 'string' && error.details !== undefined) {
      error.isDSHRemoteError = true;
      error.name = 'RemoteError';
    }
    return error;
  };
  const call = async (method, params, signal) => {
    signal?.throwIfAborted();
    const wait = signal === undefined ? undefined : `terminal-wait-${nextTerminalWait++}`;
    const cancel = () => { void hostServiceCall('terminalController/cancel', { wait }).catch(() => undefined); };
    signal?.addEventListener('abort', cancel, { once: true });
    try {
      return (await hostServiceCall(`terminalController/${method}`, { ...params, wait })) ?? undefined;
    } catch (error) {
      signal?.throwIfAborted();
      throw failure(error);
    } finally {
      signal?.removeEventListener('abort', cancel);
    }
  };
  const read = (method, params) => {
    try {
      return hostServiceCallSync(`terminalController/${method}`, params);
    } catch (error) {
      throw failure(error);
    }
  };
  const terminalHandle = ({ handle, id, pid }) => {
    const terminal = {
      id,
      pid,
      get info() { return read('info', { handle }); },
      get revision() { return read('revision', { handle }); },
      changed: (after, signal) => call('changed', { handle, after }, signal),
      write: (data) => call('write', { handle, data }),
      drain: () => call('drain', { handle }),
      read: (request) => read('read', { handle, request }),
      mark() {
        const mark = read('mark', { handle });
        return {
          lines: () => read('markLines', { handle, mark }),
          dispose: () => { read('markDispose', { handle, mark }); },
        };
      },
      inspectForeground: () => call('inspectForeground', { handle }),
      signal: (signal) => call('signal', { handle, signal }),
      close: () => call('close', { handle }),
      release() { read('release', { handle }); },
    };
    agentTerminalHandles.register(terminal, handle);
    return terminal;
  };
  return {
    ...makeRemoteProjection(TERMINAL_REMOTE),
    __bridgeProjection: 'terminalController',
    async openForAgent(agent, request, signal) {
      if (typeof agent?.id !== 'string') throw new TypeError('terminalController.openForAgent expects a live Agent');
      // The class its callers test refusals against.
      AgentTerminalError ??= (await importPackageFromPlugins('@deepseek-ai/dsh-api-terminal-controller'))?.AgentTerminalError;
      return terminalHandle(await call('open', { agentId: agent.id, request }, signal));
    },
    // Its input arrives on the uplink of a Remote call, which a plugin never runs in.
    attach() { throw new Error('Terminal attachment requires a Remote invocation'); },
    readScreen: (agent, id, request) => call('readScreen', { agentId: agent.id, id, request }),
    inspectActivity: (agent, id) => call('inspectActivity', { agentId: agent.id, id }),
  };
}
