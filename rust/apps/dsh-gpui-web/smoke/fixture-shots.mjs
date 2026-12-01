// Screenshots of the transcript fixture (`/gpui/?fixture=transcript`) in light and dark.
// Usage: node apps/dsh-gpui-web/smoke/fixture-shots.mjs --out <dir> [--chromium <path>]
import { randomUUID } from "node:crypto";
import { spawn } from "node:child_process";
import { mkdir, mkdtemp } from "node:fs/promises";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";

const { chromium } = createRequire(import.meta.url)("playwright");
const args = Object.fromEntries(process.argv.slice(2).reduce((pairs, token, index, all) => {
  if (token.startsWith("--")) pairs.push([token.slice(2), all[index + 1]]);
  return pairs;
}, []));
const out = args.out ?? "/tmp/dsh-fixture-shots";
await mkdir(out, { recursive: true });
const profile = await mkdtemp(join(tmpdir(), "dsh-gpui-fixture-"));
const host = spawn(args.host ?? "target/debug/dsh-web", ["--port", "0", "--dist", args.dist ?? "apps/web/dist"], {
  env: { ...process.env, DSH_HOME: profile, DSH_WEB_STATE_DIR: join(profile, "web-backend"), DSH_TELEMETRY_DISABLED: "1", ...(args.display ? { DISPLAY: args.display } : {}) },
  stdio: ["ignore", "pipe", "pipe"],
});
const entry = await new Promise((resolve, reject) => {
  const lines = createInterface({ input: host.stdout });
  const timer = setTimeout(() => reject(new Error("host startup timed out")), 120_000);
  lines.on("line", (line) => {
    const match = /^dsh web: (https?:\/\/\S+\?\S+)$/.exec(line);
    if (match) { clearTimeout(timer); resolve(match[1]); }
  });
});
const browser = await chromium.launch({
  executablePath: args.chromium,
  args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader", "--ignore-gpu-blocklist"],
});
try {
  for (const scheme of ["light", "dark"]) {
    const context = await browser.newContext({ viewport: { width: 1280, height: 800 }, colorScheme: scheme });
    const page = await context.newPage();
    if (args.console) page.on("console", (message) => console.log(message.text()));
    await (await context.request.get(entry)).dispose();
    const path = join(profile, `fixture-workspace-${scheme}`);
    await mkdir(path);
    const method = "workspace/create";
    await (await context.request.post(new URL(`/api/${method}`, entry).href, {
      data: { type: "client-request", rpcId: randomUUID(), method, payload: { args: { request: { path } } } },
    })).dispose();
    await page.goto(new URL("/gpui/?fixture=transcript", entry).href);
    await page.waitForTimeout(8_000);
    await page.screenshot({ path: join(out, `transcript-${scheme}.png`) });
    if (args.click) {
      const [x, y] = args.click.split(",").map(Number);
      await page.mouse.click(x, y);
      await page.waitForTimeout(800);
      await page.screenshot({ path: join(out, `transcript-${scheme}-click.png`) });
      await page.mouse.click(5, 5);
    }
    await page.mouse.move(780, 400);
    await page.mouse.wheel(0, 2000);
    await page.waitForTimeout(800);
    await page.screenshot({ path: join(out, `transcript-${scheme}-bottom.png`) });
    await context.close();
  }
} finally {
  await browser.close();
  host.kill("SIGTERM");
}
