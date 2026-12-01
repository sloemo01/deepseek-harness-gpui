// Keyless GPUI PTC integration: the `ptc` preset answers a mock `run_code` call
// with several nested sub-calls, and the transcript renders the nested rows.
//
//   node apps/dsh-gpui-web/smoke/ptc-e2e.mjs --calls 3 --color-scheme light --shots /tmp/ptc-shots
//   node apps/dsh-gpui-web/smoke/ptc-e2e.mjs --sandbox unavailable
//
// `--sandbox unavailable` keeps the default workspace-write policy, which fails
// as `sandbox-unavailable` on hosts without bubblewrap/Landlock, the same way the
// TypeScript executor does. The default runs with DSH_PERMISSION_MODE=danger-full-access.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { randomUUID } from "node:crypto";
import { mkdir, mkdtemp, readdir, readFile, rm } from "node:fs/promises";
import { createRequire } from "node:module";
import { zstdDecompressSync } from "node:zlib";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";

const { chromium } = createRequire(import.meta.url)("playwright");
const args = Object.fromEntries(process.argv.slice(2).reduce((pairs, token, index, all) => {
  if (token.startsWith("--")) pairs.push([token.slice(2), all[index + 1]]);
  return pairs;
}, []));
const calls = Number(args.calls ?? 3);
const colorScheme = args["color-scheme"] ?? "light";
const unavailable = args.sandbox === "unavailable";
assert.ok(Number.isInteger(calls) && calls >= 1 && calls <= 64, "--calls must be an integer from 1 to 64");
assert.ok(["light", "dark"].includes(colorScheme), "--color-scheme must be light or dark");
const key = "gpui-ptc-keyless";
const successText = "The program finished.";
const profile = await mkdtemp(join(tmpdir(), "dsh-gpui-ptc-"));
const processes = [];
let browser;

function launch(executable, argv, env = process.env) {
  const child = spawn(executable, argv, { env, stdio: ["ignore", "pipe", "pipe"] });
  processes.push(child);
  let errors = "";
  child.stderr.on("data", (chunk) => { errors = (errors + chunk).slice(-4096); });
  return { child, errors: () => errors };
}

function waitForOutput(process, decode, timeoutMs) {
  return new Promise((resolve, reject) => {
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
      else resolve(value);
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
  await new Promise((resolve) => {
    const deadline = setTimeout(() => child.kill("SIGKILL"), 3_000);
    child.once("exit", () => { clearTimeout(deadline); resolve(); });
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

/** Every session event written under the profile, in file order. */
async function durableEvents(root) {
  const events = [];
  const walk = async (directory) => {
    for (const entry of await readdir(directory, { withFileTypes: true }).catch(() => [])) {
      const path = join(directory, entry.name);
      if (entry.isDirectory()) await walk(path);
      else if (entry.name.endsWith(".jsonl") || entry.name.endsWith(".jsonl.zstd")) {
        const raw = await readFile(path);
        const text = entry.name.endsWith(".zstd") ? zstdFrames(raw) : raw.toString("utf8");
        for (const line of text.split("\n")) {
          try { events.push(JSON.parse(line)); } catch { /* header or partial line */ }
        }
      }
    }
  };
  await walk(root);
  return events;
}

try {
  const mock = launch(args.mock ?? "target/debug/dsh-gpui-web-llm-mock", [
    "--port", "0", "--sequence", "success,run_code_success,success", "--repeat-last", "--run-code-calls", String(calls),
    "--api-key", key, "--chunk-size", "64", "--chunk-delay-ms", "5", "--success-text", successText,
  ]);
  const baseURL = await waitForOutput(mock, (line) => {
    const value = JSON.parse(line);
    return value.type === "ready" ? value.baseURL : null;
  }, 15_000);
  const host = launch(args.host ?? "target/debug/dsh-web", [
    "--port", "0", "--dist", args.dist ?? "apps/web/dist",
  ], {
    ...process.env,
    DSH_HOME: profile,
    DSH_WEB_STATE_DIR: join(profile, "web-backend"),
    DSH_TELEMETRY_DISABLED: "1",
    DEEPSEEK_BASE_URL: baseURL,
    DEEPSEEK_API_KEY: key,
    ...(unavailable ? {} : { DSH_PERMISSION_MODE: "danger-full-access" }),
  });
  const entry = await waitForOutput(host, (line) => /^dsh web: (https?:\/\/\S+\?\S+)$/.exec(line)?.[1], 120_000);
  const url = new URL("/gpui/", entry);
  browser = await chromium.launch({
    executablePath: args.chromium,
    args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader", "--ignore-gpu-blocklist"],
  });
  const context = await browser.newContext({ viewport: { width: 1280, height: 800 }, colorScheme });
  const page = await context.newPage();
  const login = await context.request.get(entry);
  assert.ok(login.ok(), `Host login returned HTTP ${login.status()}`);
  await login.dispose();
  const path = join(profile, "gpui-ptc-workspace");
  await mkdir(path);
  const method = "workspace/create";
  const created = await context.request.post(new URL(`/api/${method}`, url).href, {
    data: { type: "client-request", rpcId: randomUUID(), method, payload: { args: { request: { path } } } },
  });
  assert.ok((await created.json()).result.ok, "workspace/create failed");
  await created.dispose();
  const errors = [];
  page.on("pageerror", (error) => { errors.push(error.message); console.error(error.message); });
  const waitFor = (condition, value, timeout = 30_000) => page.waitForFunction(condition, value, { timeout });
  const settle = () => page.evaluate(() => new Promise((resolve) => {
    window.dshGpui.repaint();
    requestAnimationFrame(() => requestAnimationFrame(resolve));
  }));
  assert.ok((await page.goto(url.href))?.ok(), "GPUI page did not load");
  await waitFor(() => {
    if (!window.dshGpui) return false;
    const { backendReady, presetsLoaded, workspacesLoaded, frames } = JSON.parse(window.dshGpui.report());
    return backendReady && presetsLoaded && workspacesLoaded && frames > 0;
  });

  // Start the Session on the `ptc` preset through the Host API, then open it in the client.
  const post = async (name, callArgs) => {
    const response = await context.request.post(new URL(`/api/${name}`, url).href, {
      data: { type: "client-request", rpcId: randomUUID(), method: name, payload: { args: callArgs } },
    });
    const { result } = await response.json();
    await response.dispose();
    assert.ok(result.ok, `${name}: ${JSON.stringify(result.error)}`);
    return result.value;
  };
  const presets = await post("agentPresets/list", {});
  console.error(JSON.stringify(presets).slice(0, 600));
  if (args.shots) await mkdir(args.shots, { recursive: true });
  const shot = async (name) => { if (args.shots) await page.screenshot({ path: join(args.shots, `${name}.png`) }); };
  await shot(`${colorScheme}-hero`);
  await page.mouse.click(680, 370);
  await settle();
  await shot(`${colorScheme}-preset-menu`);
  await page.mouse.click(Number(args["ptc-x"] ?? 680), Number(args["ptc-y"] ?? 490));
  await settle();
  await page.mouse.click(700, 420);
  await page.keyboard.type("Run a program that calls several tools");
  await settle();
  await shot(`${colorScheme}-draft`);
  const prompt = page.waitForRequest((request) => new URL(request.url()).pathname === "/api/session/prompt");
  await page.keyboard.press("Enter");
  const sent = (await prompt).postDataJSON().payload.args.request;
  assert.equal(sent.agentPreset ?? "ptc", "ptc", "the turn must run on the ptc preset");
  await waitFor(({ expected }) => JSON.parse(window.dshGpui.report()).completedTurns >= expected, { expected: 1 });
  await settle();
  await shot(`${colorScheme}-transcript`);
  await page.mouse.click(498, 196);
  await settle();
  await shot(`${colorScheme}-steps`);
  await page.mouse.click(Number(args["row-x"] ?? 480), Number(args["row-y"] ?? 250));
  await settle();
  await shot(`${colorScheme}-subcalls`);

  const events = await durableEvents(profile);
  const kinds = (kind) => events.filter((event) => event.type === kind).map((event) => event.data);
  const starts = kinds("tool/ptc-dispatch-start");
  const settles = kinds("tool/ptc-dispatch");
  if (unavailable) {
    assert.equal(starts.length, 0, "no sub-call may start when the sandbox is unavailable");
    const results = kinds("tool/result");
    assert.ok(JSON.stringify(results).includes("code run failed (sandbox-unavailable)"), JSON.stringify(results));
  } else {
    assert.equal(starts.length, calls, "one start event per sub-call");
    assert.deepEqual(settles.map((event) => event.subCallId), starts.map((event) => event.subCallId));
    const parent = starts[0].parentCallId;
    starts.forEach((event, index) => {
      assert.equal(event.subCallId, `${parent}:ptc:${index + 1}`);
      assert.equal(event.name, "bash");
      assert.equal(event.rootCallId, parent);
    });
    settles.forEach((event) => assert.equal(event.isError, false, JSON.stringify(event)));
  }
  assert.deepEqual(errors, [], "the page must not report errors");
  console.log(JSON.stringify({ ok: true, colorScheme, calls, starts: starts.length, settles: settles.length, unavailable }));
} finally {
  await browser?.close();
  for (const child of processes.reverse()) await stop(child);
  if (args.keep) console.error(`profile kept at ${profile}`); else await rm(profile, { recursive: true, force: true });
}
