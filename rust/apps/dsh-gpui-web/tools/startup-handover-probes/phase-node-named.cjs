const fs = require('node:fs');
const { registerHooks } = require('node:module');
const { performance } = require('node:perf_hooks');

function mark(event) {
  fs.appendFileSync(process.env.DSH_PHASE_LOG, `${(performance.timeOrigin + performance.now()) / 1000} ${event}\n`);
}

function label(specifier) {
  return specifier?.match(/@deepseek-ai\/[a-z\d-]+/)?.[0] ?? 'other';
}

mark('node.preload');
globalThis.dshStartupPhase = mark;
globalThis.dshStartupLabel = label;
let id = 0;
globalThis.dshStartupPhaseId = () => ++id;
const probe = registerHooks({
  load(url, context, next) {
    if (!/\/dsh-cordis-worker-[^/]+\.mjs$/.test(url)) return next(url, context);
    probe.deregister();
    const loaded = next(url, context);
    let source = Buffer.from(loaded.source).toString('utf8');
    const wrap = (start, end, phase, name) => {
      if (!source.includes(start) || !source.includes(end)) throw new Error('Startup measurement marker not found');
      source = source
        .replace(start, start + `\n  const phaseId = globalThis.dshStartupPhaseId();\n  globalThis.dshStartupPhase('${phase}.begin ' + phaseId + ' ' + globalThis.dshStartupLabel(${name}));\n  try {`)
        .replace(end, end.replace('\n}\n', `\n  } finally { globalThis.dshStartupPhase('${phase}.end ' + phaseId); }\n}\n`));
    };
    wrap(
      'async function importPluginModule(specifier, baseUrl) {',
      "    err.stack = error?.stack;\n    throw err;\n  }\n}\n\nasync function handleInspect",
      'import', 'specifier',
    );
    source = source.replace(
      'result = await handleActivate(params);',
      `const phaseId = globalThis.dshStartupPhaseId();
       globalThis.dshStartupPhase('plugin.begin ' + phaseId + ' ' + globalThis.dshStartupLabel(params.specifier));
       try { result = await handleActivate(params); }
       finally { globalThis.dshStartupPhase('plugin.end ' + phaseId); }`,
    );
    source = source.replace(
      'const rl = createInterface({ input: process.stdin, crlfDelay: Infinity });',
      "globalThis.dshStartupPhase('worker.ready');\nconst rl = createInterface({ input: process.stdin, crlfDelay: Infinity });",
    );
    return { ...loaded, source };
  },
});
