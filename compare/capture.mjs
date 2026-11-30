// Paired screenshots of the oracle (TS web UI) and GPUI client at 1280x800.
// Usage: node capture.mjs <outDir> <oracleToken> <gpuiToken>
import { chromium } from "/opt/node-tools/node_modules/playwright/index.mjs";
import { mkdirSync } from "node:fs";
import { join } from "node:path";

const [outDir, oracleToken, gpuiToken] = process.argv.slice(2);
mkdirSync(outDir, { recursive: true });

const sides = {
  oracle: { origin: "http://127.0.0.1:3080", token: oracleToken, path: "/" },
  gpui: { origin: "http://127.0.0.1:3081", token: gpuiToken, path: "/gpui/" },
};
const screens = [{ name: "home", wait: 4000 }];
const themes = ["light", "dark"];

const browser = await chromium.launch({ args: ["--no-sandbox"] });
const report = [];
for (const theme of themes) {
  for (const [side, cfg] of Object.entries(sides)) {
    const ctx = await browser.newContext({
      viewport: { width: 1280, height: 800 },
      deviceScaleFactor: 1,
      colorScheme: theme,
    });
    const page = await ctx.newPage();
    try {
      await page.goto(`${cfg.origin}/?token=${cfg.token}`, { waitUntil: "load", timeout: 60000 });
      for (const screen of screens) {
        await page.goto(`${cfg.origin}${cfg.path}`, { waitUntil: "load", timeout: 60000 });
        await page.waitForTimeout(screen.wait);
        const file = join(outDir, `${side}-${screen.name}-${theme}.png`);
        await page.screenshot({ path: file });
        report.push(`ok ${file}`);
      }
    } catch (error) {
      report.push(`fail ${side} ${theme}: ${error.message.split("\n")[0]}`);
    } finally {
      await ctx.close();
    }
  }
}
await browser.close();
console.log(report.join("\n"));
