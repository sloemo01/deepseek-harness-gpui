// Scripted subagent session against one Host, with parent and child logs written
// as normalized JSONL so the TypeScript and Rust Hosts can be diffed.
//
//   node apps/dsh-gpui-web/smoke/child-parity.mjs --host rust --out /tmp/parity/rust
//   node apps/dsh-gpui-web/smoke/child-parity.mjs --host ts   --out /tmp/parity/ts
//   diff -r /tmp/parity/ts /tmp/parity/rust
//
// The mock's `--script` answers the parent with one `subagent` call, routes the
// child's own conversation by `match`, and finishes the parent with text.
// `--host ts` runs `pnpm dsh web` from the repository root (Node 24, after
// `pnpm run build:artifacts`); `--host rust` runs target/debug/dsh-web.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { randomUUID } from "node:crypto";
import { mkdir, mkdtemp, readdir, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { createInterface } from "node:readline";
import { zstdDecompressSync } from "node:zlib";

const args = Object.fromEntries(process.argv.slice(2).reduce((pairs, token, index, all) => {
  if (token.startsWith("--")) pairs.push([token.slice(2), all[index + 1]]);
  return pairs;
}, []));
const hostKind = args.host ?? "rust";
assert.ok(["ts", "rust"].includes(hostKind), "--host must be ts or rust");
const out = resolve(args.out ?? join(tmpdir(), `child-parity-${hostKind}`));
const repoRoot = resolve(import.meta.dirname, "../../../..");
const key = "child-parity-keyless";
const childMarker = "CHILD_PARITY_MARKER";
const script = [
  { tool: "subagent", arguments: { description: "Probe child", name: "probe", prompt: `${childMarker}: reply with one short sentence.` } },
  { match: childMarker, not: "tool_result", text: "The child finished." },
  { text: "The parent finished." },
];
const profile = await mkdtemp(join(tmpdir(), "dsh-child-parity-"));
const processes = [];

function launch(executable, argv, options) {
  const child = spawn(executable, argv, { ...options, stdio: ["ignore", "pipe", "pipe"] });
  processes.push(child);
  let errors = "";
  child.stderr.on("data", (chunk) => { errors = (errors + chunk).slice(-4096); });
  return { child, errors: () => errors };
}

function waitForOutput(process, decode, timeoutMs) {
  return new Promise((resolveOutput, reject) => {
    const { child } = process;
    const lines = createInterface({ input: child.stdout });
    const timer = setTimeout(() => finish(new Error(`child startup timed out: ${process.errors()}`)), timeoutMs);
    const exit = (code) => finish(new Error(`child exited (${code}): ${process.errors()}`));
    function finish(error, value) {
      clearTimeout(timer);
      lines.close();
      child.stdout.resume();
      child.off("exit", exit);
      if (error) reject(error);
      else resolveOutput(value);
    }
    child.once("exit", exit);
    lines.on("line", (line) => {
      const value = decode(line);
      if (value) finish(null, value);
    });
  });
}

async function stop(child) {
  if (child.exitCode !== null || child.signalCode !== null || !child.pid) return;
  await new Promise((done) => {
    const deadline = setTimeout(() => child.kill("SIGKILL"), 3_000);
    child.once("exit", () => { clearTimeout(deadline); done(); });
    child.kill("SIGTERM");
  });
}

/** Session logs are a sequence of zstd frames; decode each one. */
function zstdFrames(buffer) {
  const magic = Buffer.from([0x28, 0xb5, 0x2f, 0xfd]);
  const starts = [];
  for (let at = buffer.indexOf(magic); at >= 0; at = buffer.indexOf(magic, at + 4)) starts.push(at);
  return starts.map((start, index) => zstdDecompressSync(buffer.subarray(start, starts[index + 1])).toString("utf8")).join("");
}

/** Every session log under the profile as `{ header, events }`, keyed by the file's session id. */
async function sessionLogs(root) {
  const logs = [];
  const walk = async (directory) => {
    for (const entry of await readdir(directory, { withFileTypes: true }).catch(() => [])) {
      const path = join(directory, entry.name);
      if (entry.isDirectory()) await walk(path);
      else if (entry.name.endsWith(".jsonl") || entry.name.endsWith(".jsonl.zstd")) {
        const raw = await readFile(path);
        const text = entry.name.endsWith(".zstd") ? zstdFrames(raw) : raw.toString("utf8");
        const rows = [];
        for (const line of text.split("\n")) {
          try { rows.push(JSON.parse(line)); } catch { /* partial line */ }
        }
        if (rows.length > 0) logs.push(rows);
      }
    }
  };
  await walk(root);
  return logs;
}

const isEvent = (row) => typeof row.type === "string" && row.data !== undefined;
const headerOf = (rows) => rows.find((row) => !isEvent(row) && row.id !== undefined);

/** Replace ids, timestamps, paths and URLs with stable placeholders. */
function normalizer(baseURL) {
  const ids = new Map();
  const alias = (value, prefix) => {
    if (!ids.has(value)) ids.set(value, `${prefix}${ids.size + 1}`);
    return ids.get(value);
  };
  const uuid = /[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}/g;
  const walk = (value, field) => {
    if (typeof value === "string") {
      return value
        .split(baseURL).join("<mock-url>")
        .split(profile).join("<profile>")
        .split(repoRoot).join("<repo>")
        .replace(uuid, (id) => `<id:${alias(id, "")}>`)
        .replace(/\d{4}-\d\d-\d\dT[\d:.]+(Z|\+00:00)/g, "<time>")
        .replace(/http:\/\/127\.0\.0\.1:\d+\/?/g, "<url>")
        .replace(/<profile>\/legacy-plugin-payload\/[0-9a-f]+\/?/g, "<repo>/");
    }
    if (Array.isArray(value)) return value.map((item) => walk(item, field));
    if (value && typeof value === "object") {
      return Object.fromEntries(Object.entries(value).sort(([left], [right]) => (left < right ? -1 : 1)).map(([name, item]) => {
        if (/^(createdAt|childCreatedAt|at|ts|timestamp|time|time0|time1|startedAt|endedAt|durationMs|elapsedMs|latencyMs)$/.test(name) && typeof item === "number") return [name, "<time>"];
        return [name, walk(item, name)];
      }));
    }
    return value;
  };
  return (value) => walk(value);
}

try {
  const scriptPath = join(profile, "script.json");
  await writeFile(scriptPath, JSON.stringify(script));
  const mock = launch(args.mock ?? join(repoRoot, "rust/target/debug/dsh-gpui-web-llm-mock"), [
    "--port", "0", "--sequence", "success", "--repeat-last", "--script", scriptPath,
    "--api-key", key, "--chunk-size", "64", "--chunk-delay-ms", "1",
  ], { env: process.env });
  const baseURL = await waitForOutput(mock, (line) => {
    const value = JSON.parse(line);
    return value.type === "ready" ? value.baseURL : null;
  }, 15_000);
  const env = {
    ...process.env,
    DSH_HOME: profile,
    DSH_WEB_STATE_DIR: join(profile, "web-backend"),
    DSH_TELEMETRY_DISABLED: "1",
    DEEPSEEK_BASE_URL: baseURL,
    DEEPSEEK_API_KEY: key,
  };
  const host = hostKind === "ts"
    ? launch("pnpm", ["dsh", "web", "--port", "0", "--no-open"], { cwd: repoRoot, env })
    : launch(args.web ?? join(repoRoot, "rust/target/debug/dsh-web"), ["--port", "0", "--dist", args.dist ?? join(repoRoot, "apps/web/dist")], { cwd: repoRoot, env });
  const entry = await waitForOutput(host, (line) => /(https?:\/\/\S+\?\S+)/.exec(line)?.[1], 180_000);
  const origin = new URL(entry);
  const jar = [];
  const login = await fetch(entry, { redirect: "manual" });
  for (const cookie of login.headers.getSetCookie()) jar.push(cookie.split(";")[0]);
  const post = async (name, callArgs) => {
    const response = await fetch(new URL(`/api/${name}`, origin), {
      method: "POST",
      headers: { "content-type": "application/json", cookie: jar.join("; ") },
      body: JSON.stringify({ type: "client-request", rpcId: randomUUID(), method: name, payload: { args: callArgs } }),
    });
    const { result } = await response.json();
    assert.ok(result?.ok, `${name}: ${JSON.stringify(result?.error ?? result)}`);
    return result.value;
  };
  const path = join(profile, "workspace");
  await mkdir(path);
  const workspace = await post("workspace/create", { request: { path } });
  const created = await post("session/create", { request: { workspaceId: workspace?.id ?? workspace?.workspaceId } });
  await post("session/prompt", {
    request: {
      requestId: randomUUID(),
      sessionId: created.sessionId,
      mode: "queue",
      content: [{ type: "text", text: "Delegate one probe to a subagent." }],
    },
  });

  // Done once the parent's second turn and the child's turn both ended.
  const deadline = Date.now() + 90_000;
  let logs = [];
  for (;;) {
    logs = await sessionLogs(profile);
    const ended = (rows) => rows.filter((row) => row.type === "turn/end").length;
    const child = logs.find((rows) => headerOf(rows)?.parentSession !== undefined);
    const parent = logs.find((rows) => headerOf(rows)?.parentSession === undefined && rows.some((row) => row.type === "turn/start"));
    if (child && parent && ended(child) >= 1 && ended(parent) >= 1 && parent.some((row) => JSON.stringify(row).includes("The child finished"))) break;
    assert.ok(Date.now() < deadline, `timed out waiting for the child and parent turns (${logs.length} logs)`);
    await new Promise((done) => setTimeout(done, 500));
  }
  await new Promise((done) => setTimeout(done, 1000));
  logs = await sessionLogs(profile);
  const child = logs.find((rows) => headerOf(rows)?.parentSession !== undefined);
  const parent = logs.find((rows) => headerOf(rows)?.parentSession === undefined && rows.some((row) => row.type === "turn/start"));
  const normalize = normalizer(baseURL);
  await mkdir(out, { recursive: true });
  const write = (name, rows) => writeFile(join(out, name), `${rows.map((row) => JSON.stringify(normalize(row))).join("\n")}\n`);
  await write("parent.jsonl", parent);
  await write("child.jsonl", child);
  const kinds = (rows) => rows.filter(isEvent).map((row) => row.type);
  await writeFile(join(out, "child-kinds.txt"), `${kinds(child).join("\n")}\n`);
  // The structure every Host's child log must have, independent of a TS diff.
  const childKinds = kinds(child);
  assert.deepEqual(childKinds.slice(0, 3), ["subagent/descriptor", "sandbox/mode", "approval/policy"]);
  assert.equal(childKinds.filter((kind) => kind === "user/message").length, 5, "agent instructions and skill catalog messages");
  const header = child.find((row) => row.type === "request/header");
  assert.ok(Array.isArray(header?.data?.header?.tools) && header.data.header.tools.length > 0, "request/header lists tools");
  assert.ok(JSON.stringify(child.find((row) => row.type === "system/message")).includes("subagent:delegation") === false, "the system message holds no runtime context");
  assert.ok(headerOf(child)?.agentPreset, "the child header records the composed preset");
  console.log(JSON.stringify({ ok: true, host: hostKind, out, parentEvents: parent.length, childEvents: child.length }));
} finally {
  for (const child of processes.reverse()) await stop(child);
  if (args.keep) console.error(`profile kept at ${profile}`); else await rm(profile, { recursive: true, force: true });
}
