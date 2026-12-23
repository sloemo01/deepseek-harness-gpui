# DSH Host memory dissection — first controlled pass

Date: 2026-12-06
Repo state: `claude/inspiring-dirac-t3bb9n`, release Host binary built in `.env/target-release`
Artifacts: `/Users/devin/opencode-rune-bench/host-memory-dissection.json`, `/Users/devin/opencode-rune-bench/host-memory-dissection.py`

## Workload and method

Each variant launched the release `dsh-web` Host against a cloned copy of the same real market-verification profile home. Only `home/profiles/web/package.json` activation entries were changed. Node inspector was enabled with `NODE_OPTIONS=--inspect=127.0.0.1:0 --expose-gc`; after Host ready plus 4s, the cordis worker was forced through two full GCs over CDP, allowed 500ms to settle, then measured.

Memory metric is macOS `phys_footprint` for the whole process tree. The tree shape was constant: one Rust `dsh-web` parent plus one Node cordis worker. CDP supplied `process.memoryUsage()`, V8 heap statistics, heap spaces, `process.moduleLoadList`, active handles and requests.

Variants:

- **bare**: base web app only; removed `dsh-our-free-model`, `@fixture/live-client`, and `@deepseek-ai/dsh-experimental-plugin-market-bundle` from activation
- **no-market**: model + fixture active
- **no-model**: market + fixture active
- **no-fixture**: market + model active
- **full**: market + model + fixture active

This is a first controlled pass, not a final attribution: one sample per variant, and footprint includes V8 fragmentation/reservations. The GC-controlled live-heap numbers are more reliable for direct plugin cost than the raw tree deltas.

## Results

| variant | tree footprint | parent `dsh-web` | cordis worker | Node heapUsed | ready |
|---|---:|---:|---:|---:|---:|
| bare | 268 MiB | 75 MiB | 193 MiB | 55.2 MiB | 3130 ms |
| no-market (model+fixture) | 339 MiB | 75 MiB | 264 MiB | 66.5 MiB | 3774 ms |
| no-model (market+fixture) | 278 MiB | 74 MiB | 204 MiB | 58.0 MiB | 3569 ms |
| no-fixture (market+model) | 377 MiB | 76 MiB | 301 MiB | 69.1 MiB | 3467 ms |
| full | 350 MiB | 75 MiB | 275 MiB | 69.2 MiB | 3347 ms |

## What dominates

### 1. V8 heap retention, especially `new_space`

Every worker retained a **128 MiB `new_space` allocation** after full GC. It was nearly empty post-GC but still counted in footprint because startup/activation had touched the pages.

Post-GC heap spaces:

| variant | new_space size / used | old_space size / used | large_object size / used |
|---|---:|---:|---:|
| bare | 128 / 0.1 MiB | 46.1 / 43.6 MiB | 6.0 / 5.9 MiB |
| no-market | 128 / 0.0 MiB | 55.4 / 50.8 MiB | 8.5 / 8.3 MiB |
| no-model | 128 / 0.0 MiB | 50.4 / 46.1 MiB | 6.0 / 5.9 MiB |
| no-fixture | 128 / 0.0 MiB | 60.1 / 53.2 MiB | 8.5 / 8.3 MiB |
| full | 128 / 0.0 MiB | 59.6 / 53.3 MiB | 8.5 / 8.3 MiB |

This is the largest structural finding: the worker footprint cannot be explained by live objects alone. Full activation adds only about **14 MiB heapUsed** over bare, but raw worker footprint is **82 MiB higher** in this sample. Most of that delta is retained/fragmented V8 memory plus native allocator growth, not live plugin state.

### 2. Rust Host parent is constant and already large

The Rust `dsh-web` parent stayed at **74–76 MiB** regardless of plugin activation. It is therefore not a plugin cost. It is a fixed Host cost and should be attacked independently.

Its dominant category was about **73 MiB MALLOC_SMALL**. A live `leaks` inspection of another equivalent Host parent showed 274,781 malloc nodes for 56,256 KB and zero leaks. That means this is persistent retained structure, not a simple leak.

### 3. Plugin/native allocator costs are real but smaller than V8 retention

Worker allocator categories changed with activation:

| category | bare worker | full worker | delta |
|---|---:|---:|---:|
| app-specific tag 16 (V8 heap-ish) | 137 MiB | 185 MiB | +48 MiB |
| MALLOC_SMALL | 33 MiB | 47 MiB | +14 MiB |
| MALLOC_LARGE | ~0 MiB | 18 MiB | +18 MiB |
| external memory | 4.4 MiB | 9.7 MiB | +5.3 MiB |

Again, these deltas are not pure live-object cost. They include allocator retention and fragmentation.

## Per-plugin attribution, first pass

Live heap after forced GC gives the cleanest comparison:

- bare: 55.2 MiB heapUsed
- market+fixture (`no-model`): 58.0 MiB heapUsed
- market+model (`no-fixture`): 69.1 MiB heapUsed
- full: 69.2 MiB heapUsed

Approximate inference:

| component | first-pass direct live-heap cost |
|---|---:|
| `@fixture/live-client` | negligible, roughly <0.5 MiB in this cohort |
| plugin market bundle + fixture together | about +2.8 MiB over bare |
| `dsh-our-free-model` | dominant direct plugin cost, roughly +11 MiB live heap |
| all three together | about +14 MiB live heap over bare |

Caveat: one sample per variant. V8 heap growth/fragmentation makes tree-delta attribution nonlinear; the direct live-heap inference should be repeated with medians. The ordering is nevertheless clear: the fixture is tiny, the market bundle is modest, and the model/provider plugin dominates direct live heap in this cohort.

`process.moduleLoadList` is not enough for package attribution in the bundled runtime. Most differences were Node built-ins rather than plugin files: activation variants additionally loaded `dns`, `stream/web`, `console`, and `cluster` internals. Plugin application modules are bundled/loaded in a way that does not give useful per-package filenames in this list.

## Comparison to opencode-rune service memory

The opencode-rune service reference range is **242–278 MiB**. The DSH Host tree measured here is:

- bare: **268 MiB**
- full plugin cohort: **350 MiB**

So the first-pass verdict is adverse: DSH is already at the high end of the opencode-rune service range **before plugins**, and above it with plugins active.

However, the breakdown shows a feasible attack path. The biggest fixed costs are not inherent to serving one API request:

1. 75 MiB Rust parent retained malloc memory
2. 128 MiB V8 `new_space` reservation/retention in every worker
3. V8/native allocator fragmentation that inflates plugin cost far beyond live object cost

## Lazy-activation invariant

Nehal's acceptance invariant is now the design constraint:

> Startup time must be constant regardless of how much the user modifies the UI through plugins. Zero plugins load at startup. Plugin JavaScript loads only on first surface-open as a few-ms dynamic import in the already-live app. Fifty installed plugins with heavy customization must produce the same cold/warm startup marks as zero installed plugins. Typing must be instant through the pre-Host composer. Nothing in the startup path may synchronously import plugin code.

### Enforcement shape

The invariant should be enforced as an architecture property plus a benchmark gate:

1. **Static startup graph boundary**
   - The Host startup path may load only built-in service metadata and plugin manifests/metadata needed to know that plugins exist.
   - It must not execute plugin entrypoints, import plugin runtime chunks, instantiate plugin clients, or scan/compile plugin implementation code.
   - Any plugin module import in startup is a regression, even if lazy-looking behind async/background work before input-ready.

2. **Plugin runtime metadata split**
   - Install-time or update-time produces a small manifest/index: package id, version, contributed slots, activation events, surface ids, static configuration schema, and integrity metadata.
   - Runtime startup reads only that manifest/index.
   - The plugin implementation is resolved but not imported.

3. **Surface-open activation**
   - First real use of a plugin surface triggers dynamic import for exactly the needed plugin chunk.
   - Activation is asynchronous, cached, and raced with a lightweight skeleton/cached native shell.
   - Errors are isolated to that surface and cannot block app startup/input.

4. **No plugin work before input**
   - No marketplace sync, plugin runtime mount, plugin settings hydration, plugin health checks, plugin dependency resolution, plugin migration, or plugin activation before input-ready.
   - Installed plugins may be represented in UI from metadata only.

5. **Benchmark enforcement**
   - Measure 0 plugins vs a realistic heavy cohort (target: 50 installed, several surface-customizing plugins active).
   - Cold/warm first-frame/input/content marks must be statistically identical within measurement noise.
   - A benchmark should fail if plugin implementation modules appear in the startup module/load trace or if startup marks scale with plugin count.

6. **Memory enforcement**
   - Post-input idle memory may differ only by manifest/index size, not by activated plugin implementation memory.
   - Plugin memory cost appears only after first surface-open or explicitly enabled background capability.

## Recommended attack order

1. **Reduce V8 young-generation retention**: test smaller semi-space sizing or startup/runtime heap tuning without changing behavior. Target: eliminate most of the fixed 128 MiB `new_space` cost.
2. **Dissect Rust parent allocations**: 75 MiB constant parent memory is now a fixed floor; profile allocation ownership rather than treating it as noise.
3. **Make plugin activation truly lazy**: implement the invariant above; prevents plugin count from scaling startup memory/time.
4. **Repeat cohort medians**: at least 3 runs per variant, after GC, to separate stable per-plugin cost from fragmentation noise.
5. **Add heap snapshot attribution where needed**: CDP heap snapshots or instrumentation by package activation boundary, since `moduleLoadList` is insufficient for bundled plugin code.

## Immediate implication for startup work

The Host memory profile and startup plan are the same problem: the startup path must become metadata-only for plugins, and the runtime must avoid touching large V8 spaces before input. The constant-startup invariant is not just a latency requirement; it is also the only credible path to being leaner than opencode-rune **with plugins available**.
