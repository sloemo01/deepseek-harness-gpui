const fs = require('node:fs');
const { performance } = require('node:perf_hooks');

function mark(event) {
  fs.appendFileSync(process.env.DSH_PHASE_LOG, `${(performance.timeOrigin + performance.now()) / 1000} ${event}\n`);
}

mark(`node.preload nodeStart=${performance.nodeTiming.nodeStart} v8Start=${performance.nodeTiming.v8Start} bootstrapComplete=${performance.nodeTiming.bootstrapComplete}`);
if (process.env.DSH_PHASE_MODULE_HOOKS === '1') {
const { registerHooks } = require('node:module');
let resolutionMs = 0;
let loadMs = 0;
let count = 0;
registerHooks({
  resolve(specifier, context, next) {
    const start = performance.now();
    try { return next(specifier, context); }
    finally { resolutionMs += performance.now() - start; }
  },
  load(url, context, next) {
    const start = performance.now();
    try { return next(url, context); }
    finally { loadMs += performance.now() - start; count++; }
  },
});
let lastCount = -1;
setInterval(() => {
  if (count !== lastCount) {
    mark(`node.moduleHooks count=${count} resolveMs=${resolutionMs} loadMs=${loadMs}`);
    lastCount = count;
  }
}, 25).unref();
}
