// Stands in for Anthropic's Agent SDK in tests: `query` starts the given program
// and speaks Claude Code's stream format with it, as the SDK does, and
// `deleteSession` deletes a file in the configuration folder.
import { rm } from "node:fs/promises";
import { createInterface } from "node:readline";

export async function deleteSession(id) {
  const file = `${process.env.CLAUDE_CONFIG_DIR}/${id}.jsonl`;
  await rm(file).catch((error) => {
    if (error.code !== "ENOENT") throw error;
    throw new Error(`Session ${id} not found in any project directory`);
  });
}

export function query({ prompt, options }) {
  const abort = new AbortController();
  const child = options.spawnClaudeCodeProcess({
    command: options.pathToClaudeCodeExecutable,
    args: [JSON.stringify({ ...options, env: undefined })],
    cwd: options.cwd,
    env: options.env,
    signal: abort.signal,
  });
  child.stdin.on("error", () => {});
  const send = (line) => child.stdin.write(`${JSON.stringify(line)}\n`);
  const waiting = new Map();
  const asks = new Map();
  const transports = {};
  let requests = 0;
  const request = (body) => {
    const request_id = `sdk-${(requests += 1)}`;
    send({ type: "control_request", request_id, request: body });
    return new Promise((resolve, reject) => waiting.set(request_id, { resolve, reject }));
  };
  const answer = (request_id, response) =>
    send({ type: "control_response", response: { subtype: "success", request_id, response } });

  for (const [name, { instance }] of Object.entries(options.mcpServers ?? {})) {
    const requests = new Map();
    transports[name] = {
      receive(request_id, message) {
        requests.set(message.id, request_id);
        this.onmessage(message);
      },
      send: async (message) => answer(requests.get(message.id), { mcp_response: message }),
    };
    void instance.connect(transports[name]);
  }
  const start = request({ subtype: "initialize" });
  start.catch(() => {});
  const exit = new Promise((resolve) => {
    child.on("error", resolve);
    child.on("exit", (code) => resolve(code ? new Error(`exited with code ${code}`) : undefined));
  });
  void (async () => {
    for await (const message of prompt) send(message);
    child.stdin.end();
  })();

  async function* messages() {
    for await (const text of createInterface({ input: child.stdout })) {
      const line = JSON.parse(text);
      if (line.type === "control_response") {
        const { request_id, subtype, response, error } = line.response;
        // A recording answers the first request under the id it had then.
        const id = waiting.has(request_id) ? request_id : "sdk-1";
        const { resolve, reject } = waiting.get(id) ?? {};
        waiting.delete(id);
        if (subtype === "success") resolve?.(response);
        else reject?.(new Error(error));
      } else if (line.type === "control_cancel_request") {
        asks.get(line.request_id)?.abort();
      } else if (line.request?.subtype === "mcp_message") {
        const { server_name, message } = line.request;
        transports[server_name].receive(line.request_id, message);
      } else if (line.type === "control_request") {
        const { request_id, request: ask } = line;
        const withdrawn = new AbortController();
        asks.set(request_id, withdrawn);
        const about = {
          signal: withdrawn.signal,
          requestId: request_id,
          toolUseID: ask.tool_use_id,
          description: ask.description,
          agentID: ask.agent_id,
          suggestions: ask.permission_suggestions,
          suppressAlwaysAllowRule: ask.suppress_always_allow_rule,
        };
        void options.canUseTool(ask.tool_name, ask.input, about).then((decision) => {
          if (!withdrawn.signal.aborted) answer(request_id, decision);
        });
      } else {
        yield line;
      }
    }
    const failure = await exit;
    if (failure) throw failure;
  }

  return Object.assign(messages(), {
    request,
    initializationResult: () => start,
    interrupt: () => request({ subtype: "interrupt" }),
    setModel: (model) => request({ subtype: "set_model", model }),
    setPermissionMode: (mode) => request({ subtype: "set_permission_mode", mode }),
    applyFlagSettings: (settings) => request({ subtype: "apply_flag_settings", settings }),
    cancelAsyncMessage: async (message_uuid) =>
      (await request({ subtype: "cancel_async_message", message_uuid }))?.cancelled,
    stopTask: (task_id) => request({ subtype: "stop_task", task_id }),
    getContextUsage: ({ detail }) => request({ subtype: "get_context_usage", detail }),
    usage_EXPERIMENTAL_MAY_CHANGE_DO_NOT_RELY_ON_THIS_API_YET: ({ skipBehaviors }) =>
      request({ subtype: "get_usage", skip_behaviors: skipBehaviors }),
    backgroundTasks: async (tool_use_id) =>
      (await request({ subtype: "background_tasks", tool_use_id })).backgrounded ?? true,
    close: () => child.stdin.end(),
  });
}
