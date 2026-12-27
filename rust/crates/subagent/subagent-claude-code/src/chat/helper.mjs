// Runs Claude chats through Anthropic's Agent SDK for DSH. Each line on stdin
// or stdout is JSON: `{"chat": <id>, "line": <message>}` with a message of
// Claude Code's stream format, `{"chat", "start"}`, `{"chat", "end": true}` and,
// once a chat's Claude Code is gone, `{"chat", "ended": {"error"}}`.
// It ends when stdin closes.
import { spawn } from "node:child_process";
import { createInterface } from "node:readline";
import { pathToFileURL } from "node:url";

const { query } = await import(pathToFileURL(process.argv[2]).href);
const LEAVE = 2_000;
const LAST_OUTPUT = 500;
const chats = new Map();

const wait = (time) => new Promise((resolve) => setTimeout(resolve, time));
const write = (value) => process.stdout.write(`${JSON.stringify(value)}\n`);

/** The messages of one chat, in order, until it closes. */
function inbox() {
  const waiting = [];
  let wake = () => {};
  let closed = false;
  // Called once every message has been written.
  let written = [];
  let idle = false;
  const settle = () => {
    for (const resolve of written) resolve();
    written = [];
  };
  return {
    add(message) {
      idle = false;
      waiting.push(message);
      wake();
    },
    close() {
      closed = true;
      settle();
      wake();
    },
    /** A request must not overtake a message: it may be about that message. */
    written: () => (idle || closed ? undefined : new Promise((resolve) => written.push(resolve))),
    async *[Symbol.asyncIterator]() {
      for (;;) {
        while (waiting.length > 0) yield waiting.shift();
        if (closed) return;
        // The SDK asks for the next message after it has written the last one.
        idle = true;
        settle();
        await new Promise((resolve) => (wake = resolve));
      }
    },
  };
}

function open(chat, start) {
  const say = (line) => write({ chat, line });
  const messages = inbox();
  const asks = new Map();
  let child;
  let errors = "";
  let toolServer;

  const options = {
    ...start.options,
    includePartialMessages: true,
    // What Claude's own agents say, for the chats that show them.
    forwardSubagentText: true,
    settingSources: ["user", "project", "local"],
    thinking: { type: "adaptive", display: "summarized" },
    settings: { showThinkingSummaries: true, ...start.options.settings },
    // Works with every version of Claude Code; the setting is no secret.
    settingsDelivery: "argv",
    systemPrompt: { type: "preset", preset: "claude_code", ...start.systemPrompt },
    stderr: (text) => (errors = (errors + text).slice(-4_000)),
    canUseTool: (tool, input, about) =>
      new Promise((resolve) => {
        const id = about.requestId;
        asks.set(id, resolve);
        about.signal.addEventListener("abort", () => {
          if (!asks.delete(id)) return;
          say({ type: "control_cancel_request", request_id: id });
          resolve({ behavior: "deny", message: "The question was withdrawn." });
        });
        say({
          type: "control_request",
          request_id: id,
          request: {
            subtype: "can_use_tool",
            tool_name: tool,
            input,
            description: about.description,
            tool_use_id: about.toolUseID,
            agent_id: about.agentID,
            permission_suggestions: about.suggestions,
            suppress_always_allow_rule: about.suppressAlwaysAllowRule,
          },
        });
      }),
    // A process group of its own, so that nothing Claude started stays behind.
    spawnClaudeCodeProcess: ({ command, args, cwd, env, signal }) => {
      child = spawn(command, args, { cwd, env, signal, detached: true, stdio: ["pipe", "pipe", "pipe"] });
      child.stderr.on("data", (text) => (errors = (errors + text).slice(-4_000)));
      // A program that it left behind would hold its output open.
      child.once("exit", () => void stop(child));
      return child;
    },
  };
  if (start.toolServer) {
    const requests = new Map();
    let last = 0;
    options.mcpServers = {
      [start.toolServer]: {
        type: "sdk",
        name: start.toolServer,
        // DSH answers the messages itself, so this only passes them on.
        instance: {
          async connect(transport) {
            transport.onmessage = (message) => {
              const id = `tools-${(last += 1)}`;
              requests.set(id, transport);
              say({
                type: "control_request",
                request_id: id,
                request: { subtype: "mcp_message", server_name: start.toolServer, message },
              });
            };
            await transport.start?.();
          },
          async close() {},
        },
      },
    };
    toolServer = (id, response) => {
      const transport = requests.get(id);
      if (!requests.delete(id)) return false;
      if (response.mcp_response?.id !== undefined) void transport.send(response.mcp_response);
      return true;
    };
  }

  const running = query({ prompt: messages, options });
  const requests = {
    initialize: () => running.initializationResult(),
    interrupt: () => running.interrupt(),
    set_model: ({ model }) => running.setModel(model),
    set_permission_mode: ({ mode }) => running.setPermissionMode(mode),
    apply_flag_settings: ({ settings }) => running.applyFlagSettings(settings),
    cancel_async_message: async ({ message_uuid }) => ({
      cancelled: await running.cancelAsyncMessage(message_uuid),
    }),
    stop_task: ({ task_id }) => running.stopTask(task_id),
    get_context_usage: ({ detail }) => running.getContextUsage({ detail }),
    get_usage: ({ skip_behaviors: skipBehaviors }) =>
      running.usage_EXPERIMENTAL_MAY_CHANGE_DO_NOT_RELY_ON_THIS_API_YET({ skipBehaviors }),
    // The Agent SDK has no method of its own for a conversation that is open.
    rename_session: (request) => running.request(request),
    background_tasks: async ({ tool_use_id }) => ({
      moved: await running.backgroundTasks(tool_use_id),
    }),
  };

  const receive = async (line) => {
    if (line.type === "user") return messages.add(line);
    if (line.type === "control_response") {
      const { request_id: id, response } = line.response;
      if (toolServer?.(id, response)) return;
      const resolve = asks.get(id);
      asks.delete(id);
      return resolve?.(response);
    }
    const { request_id, request } = line;
    try {
      if (request.subtype !== "initialize") await messages.written();
      const response = await requests[request.subtype](request);
      say({ type: "control_response", response: { subtype: "success", request_id, response } });
    } catch (error) {
      say({ type: "control_response", response: { subtype: "error", request_id, error: error.message } });
    }
  };

  let left;
  const leave = (failure) =>
    (left ??= (async () => {
      messages.close();
      await stop(child);
      chats.delete(chat);
      write({ chat, ended: { error: failure } });
    })());
  const gone = (async () => {
    let failure;
    try {
      for await (const message of running) say(message);
    } catch (error) {
      failure = errors.trim() || error.message;
    }
    await leave(failure);
  })();
  const end = async () => {
    messages.close();
    running.close();
    await stop(child);
    // Its last output is still read. A program that left its group can hold the
    // output open, and then nothing tells the SDK of the end.
    await Promise.race([gone, wait(LAST_OUTPUT)]);
    child?.stdout.destroy();
    await leave();
  };
  return { receive, end };
}

/** Ends the group of `child`, first by asking. */
async function stop(child) {
  if (!child?.pid) return;
  const signal = (name) => {
    try {
      process.kill(-child.pid, name);
      return true;
    } catch {
      return false; // The group is gone.
    }
  };
  if (!signal("SIGTERM")) return;
  for (let waited = 0; waited < LEAVE; waited += 50) {
    await wait(50);
    if (!signal(0)) return;
  }
  signal("SIGKILL");
}

for await (const text of createInterface({ input: process.stdin })) {
  const { chat, start, line, end } = JSON.parse(text);
  if (start) chats.set(chat, open(chat, start));
  else if (line) void chats.get(chat)?.receive(line);
  else if (end) void chats.get(chat)?.end();
}
await Promise.all([...chats.values()].map((chat) => chat.end()));
process.exit(0);
