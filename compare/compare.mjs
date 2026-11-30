// Paired oracle/GPUI screenshots at 1280x800, one theme per run.
// Usage: node compare.mjs <outDir> <theme> <oracleToken> <gpuiToken> [sides=oracle,gpui] [only=step1,step2]
// Workspaces are created through the Host RPC before the GPUI page loads; a second workspace is
// created after load to test live refresh. Mock turn sends one prompt in the first workspace.
import { chromium } from "/opt/node-tools/node_modules/playwright/index.mjs";
import { mkdirSync, writeFileSync } from "node:fs";
import { randomUUID } from "node:crypto";
import { join } from "node:path";

const [outDir, theme, oracleToken, gpuiToken, sidesArg, onlyArg] = process.argv.slice(2);
const only = onlyArg ? new Set(onlyArg.split(",")) : null;
mkdirSync(outDir, { recursive: true });
const SIDES = {
  oracle: { origin: "http://127.0.0.1:3080", token: oracleToken, path: "/" },
  gpui: { origin: "http://127.0.0.1:3081", token: gpuiToken, path: "/gpui/" },
};
const log = [];
const note = (m) => { console.log(m); log.push(m); };

async function rpc(ctx, origin, method, args) {
  const r = await ctx.request.post(`${origin}/api/${method}`, {
    data: { type: "client-request", rpcId: randomUUID(), method, payload: { args } },
  });
  const j = await r.json();
  await r.dispose();
  return j.result;
}

const browser = await chromium.launch({
  args: ["--no-sandbox", "--use-angle=swiftshader", "--enable-unsafe-swiftshader", "--ignore-gpu-blocklist"],
});

async function run(side) {
  const cfg = SIDES[side];
  const ctx = await browser.newContext({
    viewport: { width: 1280, height: 800 }, deviceScaleFactor: 1, colorScheme: theme,
  });
  const page = await ctx.newPage();
  page.on("pageerror", (e) => note(`[${side}] pageerror ${e.message.slice(0, 160)}`));
  await (await ctx.request.get(`${cfg.origin}/?token=${cfg.token}`)).dispose();
  const gpui = side === "gpui";
  const shot = async (name) => {
    if (gpui) await page.evaluate(() => new Promise((r) => { window.dshGpui.repaint(); requestAnimationFrame(() => requestAnimationFrame(r)); }));
    else await page.waitForTimeout(350);
    await page.screenshot({ path: join(outDir, `${side}-${name}.png`) });
    note(`[${side}] shot ${name}`);
  };
  const step = async (name, fn) => {
    if (only && !only.has(name)) return;
    try { await fn(); } catch (e) { note(`[${side}] FAIL ${name}: ${e.message.split("\n")[0]}`); }
  };
  const click = async (x, y) => { await page.mouse.click(x, y); await page.waitForTimeout(500); };
  const moveTo = async (x, y) => { await page.mouse.move(x, y); await page.waitForTimeout(400); };
  const report = () => page.evaluate(() => JSON.parse(window.dshGpui.report()));
  const rowY = async () => {
    if (gpui) return 314;
    const bb = await page.getByText("Here is the answer from th").first().boundingBox();
    return Math.round(bb.y + bb.height / 2);
  };
  const closeMenus = async () => { await page.keyboard.press("Escape"); await page.waitForTimeout(300); };

  // Workspaces exist before the page loads (idempotent: create returns the existing one).
  for (const n of ["cmp-ws-a", "cmp-ws-b"]) {
    mkdirSync(`/tmp/cmp/${side}-${n}`, { recursive: true });
    await rpc(ctx, cfg.origin, "workspace/create", { request: { path: `/tmp/cmp/${side}-${n}` } });
  }
  await page.goto(cfg.origin + cfg.path);
  if (gpui) {
    await page.waitForFunction(() => window.dshGpui && (() => { const r = JSON.parse(window.dshGpui.report()); return r.backendReady && r.workspacesLoaded && r.frames > 0; })(), null, { timeout: 60000 });
  } else {
    await page.waitForTimeout(5000);
    const cont = page.getByText("Continue", { exact: true });
    if (await cont.count()) { await cont.first().click(); await page.waitForTimeout(500); }
  }
  await page.waitForTimeout(1500);

  await step("home", () => shot("home"));
  await step("add-workspace", async () => {
    await click(gpui ? 258 : 257, gpui ? 248 : 250);
    await shot("add-workspace");
    await closeMenus();
  });

  // Zero-session state: a workspace created after the page loaded.
  await step("late-workspace-empty", async () => {
    const p = `/tmp/cmp/${side}-cmp-ws-late0-${theme}`;
    mkdirSync(p, { recursive: true });
    await rpc(ctx, cfg.origin, "workspace/create", { request: { path: p } });
    await page.waitForTimeout(3000);
    await shot("late-workspace-empty");
    if (!gpui) note(`[oracle] late0 listed: ${await page.evaluate(() => document.body.innerText.includes("late0"))}`);
    if (gpui) note(`[gpui] report ${JSON.stringify(await report())}`.slice(0, 400));
  });

  // First turn.
  await step("turn", async () => {
    await click(700, gpui ? 420 : 420);
    await page.keyboard.type("Compare prompt for the mock model");
    await page.waitForTimeout(300);
    await shot("home-typed");
    await page.keyboard.press("Enter");
    if (gpui) {
      await page.waitForFunction(() => JSON.parse(window.dshGpui.report()).completedTurns >= 1, null, { timeout: 60000 });
    } else {
      await page.getByText("second paragraph").first().waitFor({ timeout: 60000 });
    }
    await page.waitForTimeout(3500);
    await shot("chat-turn");
  });
  await step("rows", async () => {
    // Sessions list after the turn, hover state of the first session row.
    await moveTo(140, 700);
    await shot("sidebar-sessions");
  });
  await step("row-hover", async () => {
    await moveTo(130, await rowY());
    await shot("row-hover");
  });
  await step("row-menu", async () => {
    const y = await rowY();
    await moveTo(130, y);
    await click(195, y);
    await shot("row-menu");
    await closeMenus();
    await closeMenus();
  });
  await step("right-sidebar", async () => {
    await click(1254, 24);
    await shot("right-sidebar");
  });
  await step("right-sidebar-close", async () => {
    await click(1260, 24);
  });
  await step("header-menu", async () => {
    await click(1218, 24);
    await shot("header-menu");
    await closeMenus();
    await closeMenus();
  });
  await step("trajectory", async () => {
    await click(400, 60);
    await page.waitForTimeout(1500);
    await shot("trajectory");
    await click(322, 60);
  });
  await step("footer-menu", async () => {
    await click(60, 774);
    await shot("footer-menu");
    await closeMenus();
    await page.waitForTimeout(400);
  });
  await step("settings", async () => {
    const sections = ["general", "models", "plugins", "presets", "remote"];
    const navY = gpui ? [134, 178, 222, 266, 310] : [108, 152, 196, 240, 284];
    for (let i = 0; i < sections.length; i++) {
      await closeMenus();
      await click(60, 774);
      await click(100, 652);
      await page.waitForTimeout(1500);
      if (i > 0) { await click(300, navY[i]); await page.waitForTimeout(1200); }
      await shot(`settings-${sections[i]}`);
      await closeMenus();
      await page.waitForTimeout(500);
      if (side === "oracle" && i > 0 && (await page.getByText("Settings", { exact: true }).count())) await closeMenus();
    }
  });
  await step("plugins", async () => {
    await click(140, 138);
    await page.waitForTimeout(3000);
    await shot("plugins-3s");
    await page.waitForTimeout(12000);
    await shot("plugins-15s");
  });
  await step("automation", async () => {
    await click(140, 170);
    await page.waitForTimeout(2500);
    await shot("automation");
  });
  await step("more-menu", async () => {
    await click(140, 204);
    await shot("more-menu");
    await closeMenus();
    await closeMenus();
  });
  await step("footer-more", async () => {
    await click(60, 774);
    await shot("account-menu");
    await closeMenus();
    await closeMenus();
  });
  await step("new-session", async () => {
    await click(140, 85);
    await page.waitForTimeout(1000);
    await shot("new-session");
  });
  // Live refresh: workspace created after the page is loaded.
  await step("late-workspace", async () => {
    await rpc(ctx, cfg.origin, "workspace/create", {
      request: { path: (() => { mkdirSync(`/tmp/cmp/${side}-cmp-ws-late-${theme}`, { recursive: true }); return `/tmp/cmp/${side}-cmp-ws-late-${theme}`; })() },
    });
    await page.waitForTimeout(3000);
    await shot("late-workspace");
    const text = gpui ? null : await page.evaluate(() => document.body.innerText.includes(`cmp-ws-late`));
    note(`[${side}] late workspace listed after 3s: ${gpui ? "see screenshot" : text}`);
  });

  await ctx.close();
}

for (const side of (sidesArg ?? "oracle,gpui").split(",")) {
  try { await run(side); } catch (e) { note(`[${side}] RUN FAIL ${e.message.split("\n")[0]}`); }
}
await browser.close();
writeFileSync(join(outDir, `log-${(sidesArg ?? "both").replace(",", "")}.txt`), log.join("\n") + "\n");
