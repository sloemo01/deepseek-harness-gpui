// Keyless GPUI failure and reconnect scenarios through dsh-web and the shared mock model.
// Usage: node failure-e2e.mjs [--only name] [--color-scheme light|dark] [--debug-shots dir]
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { randomUUID } from "node:crypto";
import { mkdir, mkdtemp, rm } from "node:fs/promises";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createServer } from "node:net";
import { createInterface } from "node:readline";

const { chromium } = createRequire(import.meta.url)("playwright");
const args = Object.fromEntries(process.argv.slice(2).reduce((pairs, token, index, all) => {
  if (token.startsWith("--")) pairs.push([token.slice(2), all[index + 1]]);
  return pairs;
}, []));
const colorScheme = args["color-scheme"] ?? "light";
const key = "gpui-e2e-keyless";
const COMPOSER = { x: 700, y: 420 };

/** `cards` counters the page must report once the scenario settles. */
const SCENARIOS = [
  { name: "rate-limit", sequence: "rate_limit,rate_limit,success", extra: ["--retry-after-ms", "1000"],
    during: { retryRows: 1 }, after: { turnErrorRows: 0, completedTurns: 1 } },
  { name: "partial-disconnect", sequence: "partial_disconnect", repeat: true, timeout: 90_000,
    during: { retryRows: 1 }, after: { turnErrorRows: 1, retryRows: 1 } },
  { name: "server-error", sequence: "server_error", repeat: true, timeout: 90_000,
    after: { turnErrorRows: 1, retryRows: 1 } },
  { name: "auth-error", sequence: "auth_error", repeat: true, after: { turnErrorRows: 1, retryRows: 0 } },
  { name: "quota", sequence: "quota_exceeded", repeat: true, after: { turnErrorRows: 1, retryRows: 0 } },
  { name: "context-overflow", sequence: "context_overflow", repeat: true, after: { turnErrorRows: 1, retryRows: 0 } },
  { name: "max-tokens", sequence: "max_tokens", repeat: true, after: { maxTokensRows: 1, turnErrorRows: 0 } },
];

const processes = new Set();
function launch(executable, argv, env = process.env) {
  const child = spawn(executable, argv, { env, stdio: ["ignore", "pipe", "pipe"] });
  processes.add(child);
  let errors = "";
  child.stderr.on("data", (chunk) => { errors = (errors + chunk).slice(-4096); });
  return { child, errors: () => errors };
}
function waitForOutput(process, decode, timeoutMs) {
  return new Promise((resolve, reject) => {
    const { child } = process;
    const lines = createInterface({ input: child.stdout });
    const timer = setTimeout(() => finish(new Error("child startup timed out")), timeoutMs);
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
  processes.delete(child);
  if (child.exitCode !== null || child.signalCode !== null || !child.pid) return;
  await new Promise((resolve) => {
    const deadline = setTimeout(() => child.kill("SIGKILL"), 3_000);
    child.once("exit", () => { clearTimeout(deadline); resolve(); });
    child.kill("SIGTERM");
  });
}

const startMock = async (scenario) => {
  const mock = launch(args.mock ?? "target/debug/dsh-gpui-web-llm-mock", [
    "--port", "0", "--sequence", scenario.sequence, ...(scenario.repeat ? ["--repeat-last"] : []),
    "--api-key", key, ...(scenario.extra ?? []),
  ]);
  const baseURL = await waitForOutput(mock, (line) => {
    const value = JSON.parse(line);
    return value.type === "ready" ? value.baseURL : null;
  }, 15_000);
  return { mock, baseURL };
};
const freePort = () => new Promise((resolve) => {
  const probe = createServer().listen(0, "127.0.0.1", () => {
    const { port } = probe.address();
    probe.close(() => resolve(port));
  });
});
const startHost = async (profile, baseURL, port = 0) => {
  const host = launch(args.host ?? "target/debug/dsh-web", ["--port", String(port), "--dist", args.dist ?? "apps/web/dist"], {
    ...process.env,
    DSH_HOME: profile,
    DSH_WEB_STATE_DIR: join(profile, "web-backend"),
    DSH_TELEMETRY_DISABLED: "1",
    DEEPSEEK_BASE_URL: baseURL,
    DEEPSEEK_API_KEY: key,
  });
  const entry = await waitForOutput(host, (line) => /^dsh web: (https?:\/\/\S+\?\S+)$/.exec(line)?.[1], 120_000);
  return { host, entry };
};

let browser;
async function openPage(entry, profile) {
  browser ??= await chromium.launch({
    executablePath: args.chromium,
    args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader", "--ignore-gpu-blocklist"],
  });
  const context = await browser.newContext({
    viewport: { width: 1280, height: 800 },
    colorScheme,
    reducedMotion: args["reduced-motion"] === "true" ? "reduce" : "no-preference",
  });
  const login = await context.request.get(entry);
  assert.ok(login.ok(), `Host login returned HTTP ${login.status()}`);
  await login.dispose();
  const path = join(profile, "workspace");
  await mkdir(path);
  const method = "workspace/create";
  const response = await context.request.post(new URL(`/api/${method}`, entry).href, {
    data: { type: "client-request", rpcId: randomUUID(), method, payload: { args: { request: { path } } } },
  });
  assert.ok((await response.json()).result.ok, "workspace/create failed");
  await response.dispose();
  const page = await context.newPage();
  page.on("pageerror", (error) => { throw error; });
  assert.ok((await page.goto(new URL("/gpui/", entry).href))?.ok(), "GPUI page did not load");
  await page.waitForFunction(() => {
    if (!window.dshGpui) return false;
    const { backendReady, workspacesLoaded, frames } = JSON.parse(window.dshGpui.report());
    return backendReady && workspacesLoaded && frames > 0;
  }, undefined, { timeout: 30_000 });
  return { context, page };
}

const reportOf = (page) => page.evaluate(() => {
  const report = JSON.parse(window.dshGpui.report());
  return { ...report.cards, completedTurns: report.completedTurns };
});
const waitForReport = (page, expected, timeout) => page.waitForFunction((want) => {
  const report = JSON.parse(window.dshGpui.report());
  const have = { ...report.cards, completedTurns: report.completedTurns };
  return Object.entries(want).every(([name, value]) => (have[name] ?? 0) === value);
}, expected, { timeout, polling: 50 });
const send = async (page) => {
  await page.mouse.click(COMPOSER.x, COMPOSER.y);
  await page.waitForFunction(() => document.activeElement instanceof HTMLTextAreaElement);
  await page.keyboard.type("Say hello in one sentence.");
  await page.keyboard.press("Enter");
};
const shot = async (page, name) => {
  if (args["debug-shots"]) await page.screenshot({ path: join(args["debug-shots"], `${name}-${colorScheme}.png`) });
};

async function runScenario(scenario) {
  const profile = await mkdtemp(join(tmpdir(), "dsh-gpui-failure-"));
  const { mock, baseURL } = await startMock(scenario);
  const { host, entry } = await startHost(profile, baseURL);
  try {
    const { context, page } = await openPage(entry, profile);
    await send(page);
    const timeout = scenario.timeout ?? 45_000;
    const explain = async (error) => {
      await shot(page, `${scenario.name}-failed`);
      throw new Error(`${scenario.name}: ${error.message}\n${JSON.stringify(await reportOf(page))}`);
    };
    if (scenario.during) await waitForReport(page, scenario.during, timeout).catch(explain);
    await waitForReport(page, scenario.after, timeout).catch(explain);
    await shot(page, scenario.name);
    await context.close();
  } finally {
    await stop(host.child);
    await stop(mock.child);
    await rm(profile, { recursive: true, force: true });
  }
  console.log(`failure scenario ok: ${scenario.name}`);
}

/** Kill and restart the Host: the pill appears, then clears after recovery. */
async function runReconnect() {
  const profile = await mkdtemp(join(tmpdir(), "dsh-gpui-failure-"));
  const { mock, baseURL } = await startMock({ sequence: "success", repeat: true });
  // The page reconnects to its own origin, so the restarted Host keeps the port.
  const port = await freePort();
  let { host, entry } = await startHost(profile, baseURL, port);
  try {
    const { context, page } = await openPage(entry, profile);
    await waitForReport(page, { connectionPill: 0 }, 10_000);
    await stop(host.child);
    await waitForReport(page, { connectionPill: 1 }, 10_000);
    const { linearMemoryBytes, gpuPathTargetBytes } = await page.evaluate(() => JSON.parse(window.dshGpui.report()));
    console.log(JSON.stringify({ colorScheme, linearMemoryBytes, gpuPathTargetBytes }));
    await shot(page, "reconnect-down");
    ({ host, entry } = await startHost(profile, baseURL, port));
    // The restarted Host issues a fresh launch token and cookie key.
    const login = await context.request.get(entry);
    assert.ok(login.ok(), `restarted Host login returned HTTP ${login.status()}`);
    await login.dispose();
    await waitForReport(page, { connectionPill: 0 }, 40_000);
    await shot(page, "reconnect-recovered");
    await context.close();
  } finally {
    await stop(host.child);
    await stop(mock.child);
    await rm(profile, { recursive: true, force: true });
  }
  console.log("failure scenario ok: reconnect");
}

try {
  for (const scenario of SCENARIOS) {
    if (!args.only || args.only === scenario.name) await runScenario(scenario);
  }
  if (!args.only || args.only === "reconnect") await runReconnect();
} finally {
  await browser?.close();
  await Promise.all([...processes].map(stop));
}
