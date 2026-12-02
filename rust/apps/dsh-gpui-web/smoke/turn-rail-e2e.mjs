// Keyless GPUI turn rail check through dsh-web and the shared mock model.
//
// Builds a session longer than the opening window, opens it, and verifies the
// rail: outline marks for unloaded Turns, the hover preview, landing on a
// loaded Turn, and the busy pulse while a jump pages older history in.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { randomUUID } from "node:crypto";
import { mkdir, mkdtemp, rm } from "node:fs/promises";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";

const { chromium } = createRequire(import.meta.url)("playwright");
const args = Object.fromEntries(process.argv.slice(2).reduce((pairs, token, index, all) => {
  if (token.startsWith("--")) pairs.push([token.slice(2), all[index + 1]]);
  return pairs;
}, []));
const turns = Number(args.turns ?? 40);
const colorScheme = args["color-scheme"] ?? "light";
assert.ok(["light", "dark"].includes(colorScheme), "--color-scheme must be light or dark");
const reducedMotion = args["reduced-motion"] === "true";
const key = "gpui-e2e-keyless";
const profile = await mkdtemp(join(tmpdir(), "dsh-gpui-turn-rail-"));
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
    const timer = setTimeout(() => finish(new Error("child startup timed out")), timeoutMs);
    const fail = (error) => finish(error);
    const exit = (code) => finish(new Error(`child exited (${code}): ${process.errors()}`));
    function finish(error, value) {
      clearTimeout(timer);
      lines.close();
      child.stdout.resume();
      child.off("error", fail);
      child.off("exit", exit);
      if (error) reject(error);
      else resolve(value);
    }
    child.once("error", fail);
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
    child.once("exit", () => {
      clearTimeout(deadline);
      resolve();
    });
    child.kill("SIGTERM");
  });
}

try {
  const mock = launch(args.mock ?? "target/debug/dsh-gpui-web-llm-mock", [
    "--port", "0", "--sequence", "success", "--repeat-last", "--api-key", key,
    "--success-text", "All done",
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
  });
  const entry = await waitForOutput(host, (line) => /^dsh web: (https?:\/\/\S+\?\S+)$/.exec(line)?.[1], 120_000);
  const url = new URL("/gpui/", entry);
  browser = await chromium.launch({
    executablePath: args.chromium,
    args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader", "--ignore-gpu-blocklist"],
  });
  const context = await browser.newContext({
    viewport: { width: 1600, height: 900 },
    colorScheme,
    reducedMotion: reducedMotion ? "reduce" : "no-preference",
  });
  const login = await context.request.get(entry);
  assert.ok(login.ok(), `Host login returned HTTP ${login.status()}`);
  await login.dispose();
  const call = async (method, request) => {
    const response = await context.request.post(new URL(`/api/${method}`, url).href, {
      data: { type: "client-request", rpcId: randomUUID(), method, payload: { args: { request } } },
    });
    const { result } = await response.json();
    await response.dispose();
    assert.ok(result.ok, `${method}: ${JSON.stringify(result.error)}`);
    return result.value;
  };

  const path = join(profile, "Parity workspace");
  await mkdir(path);
  const { workspace } = await call("workspace/create", { path });
  const { sessionId } = await call("session/create", { workspaceId: workspace.workspaceId });
  const address = { kind: "session", sessionId };
  const ended = async () => {
    const page = await call("session/events", { address, maxMessages: 1 });
    return page.records.filter(({ event }) => event.type === "turn/end").length > 0
      ? page.records.at(-1).event : null;
  };
  for (let turn = 1; turn <= turns; turn += 1) {
    await call("session/prompt", {
      requestId: randomUUID(), sessionId, mode: "queue",
      content: [{ type: "text", text: `Rail prompt ${turn}: describe step ${turn} of the fixture.` }],
    });
    const deadline = Date.now() + 30_000;
    for (;;) {
      const last = await ended();
      if (last?.type === "turn/end" && last.data.turn === turn) break;
      assert.ok(Date.now() < deadline, `turn ${turn} did not end`);
      await new Promise((resolve) => setTimeout(resolve, 50));
    }
  }
  console.log(`Created ${turns} turns`);
  const opened = await call("session/events", { address, maxMessages: 48 });
  console.log(`window: ${opened.records.length} records from seq ${opened.records[0]?.event.seq}, hasMore ${opened.hasMore}`);
  const older = await call("session/events", { address, beforeSeq: opened.records[0]?.event.seq, maxMessages: 500, turnWindow: { minMessages: 200, minTurns: 2 } });
  console.log(`older: ${older.records.length} records from seq ${older.records[0]?.event.seq} to ${older.records.at(-1)?.event.seq}, hasMore ${older.hasMore}, keys ${Object.keys(older)}`);
  const projections = await call("session/projections", { sessionId });
  const outline = projections.values?.turnOutline;
  console.log(`projection keys: ${JSON.stringify(Object.fromEntries(Object.entries(projections.values ?? {}).map(([k, v]) => [k, JSON.stringify(v)?.slice(0, 120)])))}`);
  console.log(`turnOutline: ${Array.isArray(outline) ? outline.length : "?"} ${JSON.stringify(outline?.[0])}`);

  const page = await context.newPage();
  const errors = [];
  page.on("pageerror", (error) => errors.push(error.message));
  page.on("console", (message) => {
    if (["error", "warning"].includes(message.type())) console.warn(`[console] ${message.text().slice(0, 300)}`);
  });
  const outDir = args.out ?? join(profile, "shots");
  await mkdir(outDir, { recursive: true });
  const shot = (name) => page.screenshot({ path: join(outDir, `${colorScheme}${reducedMotion ? "-reduced" : ""}-${name}.png`) });
  const rail = () => page.evaluate(() => JSON.parse(window.dshGpui.turnRail()));
  const waitFor = async (predicate, arg) => {
    try {
      await page.waitForFunction(predicate, arg, { timeout: 30_000 });
    } catch (error) {
      const state = await page.evaluate(() => window.dshGpui?.turnRail()).catch(() => null);
      const { marks, ...rest } = JSON.parse(state ?? "{}");
      console.error(`waitFor failed: ${predicate.toString().slice(0, 160)} arg=${arg}`);
      console.error(`rail: ${JSON.stringify(rest)} marks=${JSON.stringify(marks?.filter((mark) => mark.loaded).map((mark) => [mark.turn, mark.line]))}`);
      throw error;
    }
  };
  await page.goto(url.href);
  await waitFor(() => window.dshGpui && JSON.parse(window.dshGpui.report()).sessionRows > 0);
  await shot("sidebar");
  await page.mouse.click(Number(args["row-x"] ?? 140), Number(args["row-y"] ?? 354));
  await waitFor(() => JSON.parse(window.dshGpui.turnRail())?.outline > 1);
  await shot("opened");
  console.log(`opened: ${JSON.stringify((({ marks, ...rest }) => rest)(await rail()))}`);
  // Scroll the transcript to its floor, where the latest Turn is active.
  await page.mouse.move(900, 400);
  for (let i = 0; i < 80; i += 1) await page.mouse.wheel(0, 2000);
  await waitFor((turn) => JSON.parse(window.dshGpui.turnRail()).active === turn, turns);
  let state = await rail();
  const unloaded = state.marks.filter((mark) => !mark.loaded);
  console.log(`Rail: ${state.marks.length} marks, ${unloaded.length} unloaded, active ${state.active}, outline ${state.outline}, refreshes ${JSON.stringify(state.refreshes)}, turns ${state.marks[0]?.turn}..${state.marks.at(-1)?.turn}`);
  assert.equal(state.marks.length, turns, "the outline names every turn");
  assert.ok(unloaded.length > 0, "the opening window leaves older turns unloaded");
  assert.equal(state.active, turns, "the latest turn is active at the floor");
  await shot("rail");

  const [frameX, , frameW] = state.frame;
  const markX = frameX + 6;
  const visible = (mark) => mark.y > state.frame[1] + 24 && mark.y < state.frame[1] + state.frame[3] - 24;
  const loadedMark = state.marks.filter((mark) => mark.loaded && visible(mark)).at(0);
  assert.ok(loadedMark, "a loaded mark is visible in the rail");
  await page.mouse.move(markX, loadedMark.y);
  await waitFor((turn) => JSON.parse(window.dshGpui.turnRail()).preview === turn, loadedMark.turn);
  await page.waitForTimeout(60);
  await shot("preview-mid");
  await page.waitForTimeout(200);
  await shot("preview-settled");
  await page.mouse.click(markX, loadedMark.y);
  await waitFor((turn) => JSON.parse(window.dshGpui.turnRail()).active === turn, loadedMark.turn);
  console.log(`Landed on loaded turn ${loadedMark.turn}`);
  await page.mouse.move(frameX + frameW + 400, 400);
  await waitFor(() => JSON.parse(window.dshGpui.turnRail()).preview === null);

  // Bring the oldest marks into the rail, then jump to an unloaded Turn.
  const scrollY = () => page.evaluate(() => JSON.parse(window.dshGpui.report()).transcriptScrollY);
  // Landing near the window top may page older history; let it settle first.
  let settled = await scrollY();
  for (let stable = 0; stable < 5; ) {
    await page.waitForTimeout(200);
    const next = await scrollY();
    stable = next === settled ? stable + 1 : 0;
    settled = next;
  }
  const beforeWheel = settled;
  await page.mouse.move(markX, state.frame[1] + state.frame[3] / 2);
  for (let i = 0; i < 20; i += 1) await page.mouse.wheel(0, -200);
  await page.waitForTimeout(100);
  assert.equal(await scrollY(), beforeWheel, "wheel over the rail leaves the transcript in place");
  state = await rail();
  const target = state.marks.filter((mark) => !mark.loaded && visible(mark)).at(0);
  assert.ok(target, "an unloaded mark scrolls into view");
  // Hold the page so the pulse is observable.
  let release;
  const held = new Promise((resolve) => { release = resolve; });
  await page.route("**/api/session/events", async (route) => {
    await held;
    await route.continue();
  });
  await page.mouse.click(markX, target.y);
  await waitFor((turn) => JSON.parse(window.dshGpui.turnRail()).busy === turn, target.turn);
  await shot("busy-a");
  await page.waitForTimeout(500);
  await shot("busy-b");
  release();
  await page.unroute("**/api/session/events");
  await waitFor(() => JSON.parse(window.dshGpui.turnRail()).busy === null);
  await page.mouse.move(frameX + frameW + 400, 400);
  await waitFor((turn) => {
    const state = JSON.parse(window.dshGpui.turnRail());
    return state.marks.find((mark) => mark.turn === turn)?.loaded && state.active === turn;
  }, target.turn);
  await page.waitForTimeout(400);
  await shot("jumped");
  console.log(`Jumped to unloaded turn ${target.turn}`);
  assert.deepEqual(errors, []);
  console.log(`Screenshots: ${outDir}`);
} finally {
  await browser?.close();
  await Promise.all(processes.map(stop));
  if (!args.out) await rm(profile, { recursive: true, force: true });
}
