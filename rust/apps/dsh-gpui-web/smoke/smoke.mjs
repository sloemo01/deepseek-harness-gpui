// Browser smoke test for the GPUI wasm client.
//
// Usage: node smoke.mjs [--url <page>] [--dir <artifact dir>] [--frames <n>]
//                       [--screenshot <png>] [--max-growth-bytes <n>]
//                       [--entry-url-file <path>] [--chromium <executable>] [--text true]
//
// With --dir, serves the artifact directory over a local static server; with
// --url, loads a page served elsewhere (for example dsh-web's /gpui/). Fails
// unless the frame loop advances, and reports wasm linear memory in bytes at
// boot, after first paint, and after a steady-state window of repaints.

import { createServer } from "node:http";
import { readFile, writeFile } from "node:fs/promises";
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
const warmupFrames = Number(args["warmup-frames"] ?? 60);
const settleSamples = Number(args["settle-samples"] ?? 3);
const settleIntervalMs = Number(args["settle-interval-ms"] ?? 500);
const settleTimeoutMs = Number(args["settle-timeout-ms"] ?? 30_000);

const MIME = {
  ".html": "text/html",
  ".css": "text/css",
  ".svg": "image/svg+xml",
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
const target = args.url ?? local?.url;
if (!target) throw new Error("pass --dir <artifact dir> or --url <page>");
const textMode = args.text === "true";
const url = new URL(target);
if (textMode) url.search = "?gpui-text-test";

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

const setTextPage = (index) => page.evaluate((value) => new Promise((resolve) => {
  window.dshGpui.setTextPage(value);
  window.dshGpui.repaint();
  requestAnimationFrame(() => requestAnimationFrame(resolve));
}), index);

async function compareTextPixels(before, after) {
  if (before.equals(after)) return { changedPixels: 0, maxChannelDifference: 0 };
  return page.evaluate(async ([before, after]) => {
    async function pixels(base64) {
      const bytes = Uint8Array.from(atob(base64), (byte) => byte.charCodeAt(0));
      const image = await createImageBitmap(new Blob([bytes], { type: "image/png" }));
      try {
        const canvas = new OffscreenCanvas(image.width, image.height);
        const context = canvas.getContext("2d");
        context.drawImage(image, 0, 0);
        return context.getImageData(0, 0, image.width, image.height).data;
      } finally {
        image.close();
      }
    }
    const [a, b] = await Promise.all([pixels(before), pixels(after)]);
    let changedPixels = 0;
    let maxChannelDifference = 0;
    for (let offset = 0; offset < a.length; offset += 4) {
      const difference = Math.max(
        Math.abs(a[offset] - b[offset]),
        Math.abs(a[offset + 1] - b[offset + 1]),
        Math.abs(a[offset + 2] - b[offset + 2]),
        Math.abs(a[offset + 3] - b[offset + 3]),
      );
      if (difference) changedPixels++;
      maxChannelDifference = Math.max(maxChannelDifference, difference);
    }
    return { changedPixels, maxChannelDifference };
  }, [before.toString("base64"), after.toString("base64")]);
}

async function exerciseAtlas() {
  await setTextPage(0);
  const clip = { x: 24, y: 24, width: 650, height: 150 };
  const before = await page.screenshot({ clip });
  const initial = await report();
  await page.evaluate(async () => {
    for (let index = 2; index < 98; index++) {
      window.dshGpui.setTextPage(index);
      window.dshGpui.repaint();
      await new Promise((resolve) => requestAnimationFrame(resolve));
    }
  });
  const pressure = await report();
  if (pressure.atlasEvictedTiles <= initial.atlasEvictedTiles) {
    throw new Error("text pressure did not evict any atlas tiles");
  }
  if (pressure.atlasTextures[0] !== 4 || pressure.gpuAtlasTextureBytes > 4 * 1024 * 1024) {
    throw new Error(`text atlas GPU cap exceeded or untested: ${pressure.gpuAtlasTextureBytes} bytes`);
  }
  await setTextPage(0);
  const after = await page.screenshot({ clip });
  const pixels = await compareTextPixels(before, after);
  // Atlas relocation changes floating-point texture coordinates. Permit one
  // channel step from GPU interpolation and require the glyph coverage to remain.
  if (pixels.maxChannelDifference > 1) {
    if (args.screenshot) {
      await writeFile(`${args.screenshot}.before.png`, before);
      await writeFile(`${args.screenshot}.after.png`, after);
    }
    throw new Error("atlas eviction changed the reference text pixels");
  }
  return { initial, pressure, restored: await report(), pixels };
}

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
  const response = await page.goto(url.href);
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
  const atlasTest = textMode ? await exerciseAtlas() : null;
  if (textMode) {
    if (args.screenshot) await page.screenshot({ path: args.screenshot });
    await setTextPage(1);
  }
  await page.evaluate(() => new Promise((resolve) => {
    window.dshGpui.repaint();
    requestAnimationFrame(() => requestAnimationFrame(resolve));
  }));
  const firstPaint = await report();
  // Late startup data (session list, catalogs, fonts) grows linear memory once
  // after first paint. The steady-state window starts only after memory has
  // stopped changing for `settleSamples` consecutive samples.
  await page.evaluate(async (count) => {
    for (let frame = 0; frame < count; frame++) {
      window.dshGpui.repaint();
      await new Promise((resolve) => requestAnimationFrame(resolve));
    }
  }, warmupFrames);
  let settled = await report();
  for (let stable = 0, waited = 0; stable < settleSamples; waited += settleIntervalMs) {
    if (waited > settleTimeoutMs) throw new Error("linear memory did not settle before the steady-state window");
    await new Promise((resolve) => setTimeout(resolve, settleIntervalMs));
    const sample = await report();
    stable = sample.linearMemoryBytes === settled.linearMemoryBytes ? stable + 1 : 0;
    settled = sample;
  }
  await page.evaluate(async (count) => {
    for (let frame = 0; frame < count; frame++) {
      window.dshGpui.repaint();
      await new Promise((resolve) => requestAnimationFrame(resolve));
    }
  }, steadyFrames);
  await waitForFrames(settled.frames + steadyFrames, 5_000);
  const steady = await report();
  if (args.screenshot && !textMode) await page.screenshot({ path: args.screenshot });
  const growth = steady.linearMemoryBytes - settled.linearMemoryBytes;
  const warmupGrowthBytes = settled.linearMemoryBytes - firstPaint.linearMemoryBytes;
  console.log(JSON.stringify({ boot, atlasTest, firstPaint, settled, steady, warmupGrowthBytes, steadyGrowthBytes: growth }, null, 2));
  if (steady.frames < settled.frames + steadyFrames) {
    console.error("FAIL: frame loop did not advance");
    exitCode = 1;
  }
  if (growth > maxGrowth) {
    console.error(`FAIL: steady-state linear memory grew ${growth} bytes (limit ${maxGrowth})`);
    exitCode = 1;
  }
  if (textMode && (
    steady.gpuBufferBytes !== settled.gpuBufferBytes
    || steady.gpuAtlasTextureBytes !== settled.gpuAtlasTextureBytes
    || steady.scratchCapacityBytes !== settled.scratchCapacityBytes
  )) {
    console.error("FAIL: renderer allocations changed during steady-state text repaint");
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
