// Browser smoke test for the GPUI wasm client.
//
// Usage: node smoke.mjs [--url <page>] [--dir <artifact dir>] [--frames <n>]
//                       [--screenshot <png>] [--max-growth-bytes <n>]
//                       [--entry-url-file <path>] [--chromium <executable>]
//
// With --dir, serves the artifact directory over a local static server; with
// --url, loads a page served elsewhere (for example dsh-web's /gpui/). Fails
// unless the frame loop advances, and reports wasm linear memory in bytes at
// boot, after first paint, and after a steady-state window of repaints.

import { createServer } from "node:http";
import { readFile } from "node:fs/promises";
import { extname, join, normalize } from "node:path";
import { createRequire } from "node:module";

// `require` honours a globally installed Playwright (NODE_PATH); ESM imports do not.
const { chromium } = createRequire(import.meta.url)("playwright");

const args = Object.fromEntries(
  process.argv.slice(2).reduce((pairs, value, index, all) => {
    if (value.startsWith("--")) pairs.push([value.slice(2), all[index + 1]]);
    return pairs;
  }, []),
);
const steadyFrames = Number(args.frames ?? 300);
const maxGrowth = Number(args["max-growth-bytes"] ?? 0);

const MIME = {
  ".html": "text/html",
  ".css": "text/css",
  ".js": "text/javascript",
  ".wasm": "application/wasm",
};

async function serve(dir) {
  const server = createServer(async (request, response) => {
    const path = normalize(new URL(request.url, "http://x").pathname).replace(/^\/+/, "") || "index.html";
    try {
      const body = await readFile(join(dir, path));
      response.writeHead(200, { "content-type": MIME[extname(path)] ?? "application/octet-stream" });
      response.end(body);
    } catch {
      response.writeHead(404);
      response.end();
    }
  });
  await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
  return { server, url: `http://127.0.0.1:${server.address().port}/` };
}

const local = args.dir ? await serve(args.dir) : null;
const url = args.url ?? local?.url;
if (!url) throw new Error("pass --dir <artifact dir> or --url <page>");

const browser = await chromium.launch({
  executablePath: args.chromium,
  args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader", "--ignore-gpu-blocklist"],
});
const page = await browser.newPage({ viewport: { width: 1280, height: 800 } });
const errors = [];
page.on("console", (message) => {
  const text = message.text();
  if (message.type() === "error") errors.push(text);
  console.log(`[page:${message.type()}] ${text}`);
});
page.on("pageerror", (error) => errors.push(String(error)));

const report = () => page.evaluate(() => JSON.parse(window.dshGpui.report()));
const waitForFrames = async (frames, timeout) => {
  await page.waitForFunction(
    (target) => window.dshGpui && JSON.parse(window.dshGpui.report()).frames >= target,
    frames,
    { timeout, polling: 50 },
  );
};

let exitCode = 0;
try {
  if (args["entry-url-file"]) {
    // Sign in through the Host launcher URL. The GPUI page shares its cookie.
    const entry = (await readFile(args["entry-url-file"], "utf8")).trim();
    const login = await page.request.get(entry);
    if (!login.ok()) {
      throw new Error(`Host login returned HTTP ${login.status()}`);
    }
    await login.dispose();
  }
  const response = await page.goto(url);
  if (!response?.ok()) throw new Error(`GPUI page returned HTTP ${response?.status()}`);

  await page.waitForFunction(() => window.dshGpui, null, { timeout: 60_000 });
  const boot = await report();
  await waitForFrames(1, 60_000);
  if (args.url) {
    await page.waitForFunction(() => {
      const { backendReady, presetsLoaded, workspacesLoaded } = JSON.parse(window.dshGpui.report());
      return backendReady && presetsLoaded && workspacesLoaded;
    }, null, { timeout: 30_000 });
  }
  await page.evaluate(() => new Promise((resolve) => {
    window.dshGpui.repaint();
    requestAnimationFrame(() => requestAnimationFrame(resolve));
  }));
  const firstPaint = await report();
  await page.evaluate(async (count) => {
    for (let frame = 0; frame < count; frame++) {
      window.dshGpui.repaint();
      await new Promise((resolve) => requestAnimationFrame(resolve));
    }
  }, steadyFrames);
  await waitForFrames(firstPaint.frames + steadyFrames, 5_000);
  const steady = await report();
  if (args.screenshot) await page.screenshot({ path: args.screenshot });
  const growth = steady.linearMemoryBytes - firstPaint.linearMemoryBytes;
  console.log(JSON.stringify({ boot, firstPaint, steady, steadyGrowthBytes: growth }, null, 2));
  if (steady.frames < firstPaint.frames + steadyFrames) {
    console.error("FAIL: frame loop did not advance");
    exitCode = 1;
  }
  if (growth > maxGrowth) {
    console.error(`FAIL: steady-state linear memory grew ${growth} bytes (limit ${maxGrowth})`);
    exitCode = 1;
  }
  if (errors.length) {
    console.error(`FAIL: ${errors.length} page error(s)`);
    exitCode = 1;
  }
} catch (error) {
  console.error(`FAIL: ${error}`);
  if (args.screenshot) await page.screenshot({ path: args.screenshot }).catch(() => {});
  exitCode = 1;
} finally {
  await browser.close();
  local?.server.close();
}
process.exit(exitCode);
