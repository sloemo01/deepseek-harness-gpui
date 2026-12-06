const fs = require('node:fs');
const { registerHooks } = require('node:module');
const { performance } = require('node:perf_hooks');

function mark(event) {
  fs.appendFileSync(process.env.DSH_PHASE_LOG, `${(performance.timeOrigin + performance.now()) / 1000} ${event}\n`);
}

mark('node.preload');
globalThis.dshStartupPhase = mark;
let id = 0;
globalThis.dshStartupPhaseId = () => ++id;
const hook = registerHooks({
  load(url, context, next) {
    if (!/\/dsh-cordis-worker-[^/]+\.mjs$/.test(url)) return next(url, context);
    hook.deregister();
    const loaded = next(url, context);
    const source = Buffer.from(loaded.source).toString('utf8');
    const importStart = 'async function importPluginModule(specifier, baseUrl) {';
    const importEnd = "    err.stack = error?.stack;\n    throw err;\n  }\n}\n\nasync function handleInspect";
    const workerReady = "const rl = createInterface({ input: process.stdin, crlfDelay: Infinity });";
    for (const marker of [importStart, importEnd, workerReady]) {
      if (!source.includes(marker)) throw new Error('Startup measurement marker not found');
    }
    return { ...loaded, source: source
      .replace(importStart, importStart + "\n  const phaseId = globalThis.dshStartupPhaseId();\n  globalThis.dshStartupPhase('import.begin ' + phaseId);\n  try {")
      .replace(importEnd, importEnd.replace('\n}\n', "\n  } finally { globalThis.dshStartupPhase('import.end ' + phaseId); }\n}\n"))
      .replace(workerReady, "globalThis.dshStartupPhase('worker.ready');\n" + workerReady)
    };
  },
});
