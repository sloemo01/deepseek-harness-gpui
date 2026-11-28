# Memory Composition Audit — Post-Wave Regression Analysis

Audit lane: `devin/vm4rem-memory-regression-audit` at central `9653b2ccec`.
Mandate: whole-app base/light-use memory under 150 MiB.

## Measured evidence (2026-11-28, macOS arm64, debug binaries)

Captured with the real `dsh-gpui` shell supervising the real `dsh` Host in an
isolated instance (`memory-rss-harness --allow-debug --measure-only`), plus
`vmmap -summary` per process at quiescence:

| process | ps RSS | physical footprint | dirty writeable |
|---|---|---|---|
| `dsh-gpui` shell | 104.4 MiB | 47.5 MiB | ~40 MiB |
| `dsh` host | 35.4 MiB | 8.4 MiB | ~6.4 MiB |
| `node` JS-bridge child | 43.5 MiB | 12.7 MiB | ~12 MiB |
| **whole tree** | **182.9 MiB** | **~68.6 MiB** | |

Startup ramp (harness samples): shell 15.8 → 104.4 MiB over ~4 s while the
composition boots; quiescent growth afterwards **0.1 MiB across 17 s** — no
idle leak. Process tree cleans up fully on quit.

Release-mode measurement quoted by the lane assignment (central `9653b2ccec`):
shell 132.7 MiB + host tree 71.2 MiB = 203.9 MiB ps RSS vs pre-wave
97–103 + 30 = 127–133 MiB. Regression delta ≈ +30 MiB shell, +41 MiB host.

## Per-component memory budget and attribution

### Host tree (+41 MiB regression): the Node.js compatibility bridge

- The host spawns **one** lazily-created `node` worker
  (`crates/cordis/src/js_bridge/node_worker.rs` — spawned on first use, not at
  process start; reused for every activation, never per-session).
- An idle Node.js 22+ process has a **floor of ~40 MiB ps RSS / ~12.7 MiB
  physical footprint** on macOS arm64 (verified with a bare `node -e` REPL:
  40.1 MiB RSS regardless of `--max-semi-space-size` /
  `--max-old-space-size`). V8 isolate + ICU + openssl baseline; GC tuning
  flags do not lower the floor measurably.
- The bridge worker is observed at 43.5 MiB RSS / 12.7 MiB footprint after
  booting the desktop profile, i.e. the product plugins it hosts add only
  ~3 MiB over the bare runtime floor at idle.

**Why it is structurally required (numbers):** the desktop profile composes
`@deepseek-ai/dsh-base` + `@deepseek-ai/dsh-web-app`, whose patch layers
enumerate **223 plugin rows**. Native factories currently cover roughly 20 of
them (`register_core_factories` / `register_host_factories` / startup
registrations). Every other row — including boot-critical product rows the
wave integrations made active (api controllers, settings, terminal plane,
skills, tools, UI-state projections) — activates through the JavaScript
compatibility boundary, which is the oracle-faithful behaviour: in the
TypeScript oracle these plugins are the product. Dropping the bridge means
dropping the composition, violating oracle fidelity. Pre-wave baselines were
lower because fewer composition rows actually activated (the wave wired the
production command/terminal/provider planes). The cost is the price of the
product now genuinely running, not waste.

Note on measurement: of node's 43.5 MiB ps RSS, only ~12.7 MiB is real
incremental memory pressure — the rest is shared dyld-cache/library pages ps
attributes in full to every process. The +41 MiB host regression overstates
real new pressure by roughly 3×; the real regression is ~13–15 MiB.

### Shell (+30 MiB regression): `dsh-gpui`

vmmap composition at quiescence (47.5 MiB physical footprint):

| component | dirty size | class |
|---|---|---|
| IOSurface + IOAccelerator (GPU window surfaces) | ~18.5 MiB | structural — any GPU-rendered desktop window pays this per window |
| MALLOC_SMALL/TINY/LARGE (Rust/GPUI heap: text shaping, terminal projection, settings catalogs, images) | ~18.7 MiB | partially auditable |
| thread stacks + metadata + misc frameworks | ~3 MiB | structural |
| `__DATA_CONST`/`__AUTH_CONST` dirty slices | ~5 MiB | structural (relocations) |

The shell regression vs pre-wave is consistent with the wave landing real UI
surface area (terminal rendering, live session streaming, settings state,
composer geometry): more glyphs shaped, more projection state held, more GPU
surfaces. ps-RSS comparisons between builds additionally inflate because
`__AUTH_CONST`/`__DATA_CONST` resident-page counts vary with link layout, not
with behaviour. No leak: quiescent growth is flat (0.1 MiB over 17 s) and the
transcript/composer memory probes (`composer_memory.rs`) bound per-turn
growth.

## Cheap-fix evaluation (task hints)

- **lazy init** — already done: the node worker spawns on first legacy use,
  not at host start (verified: `worker: Mutex<Option<WorkerProcess>>`).
- **leak-once instead of per-session** — already done: one bridge worker per
  host, one `reqwest::Client` per provider instance; discovery clients are
  transient and dropped with the request.
- **rustls native-cert cost** — the host only builds a rustls server config
  when TLS is configured (not in desktop light use); client-side cert loading
  lives inside per-provider reqwest clients that exist only when a provider
  is configured.
- **credential watchers / plugin inventory clones** — boot inventory and diff
  rows are small bounded vecs (223 rows × small strings ≈ tens of KiB) held
  once per boot; not a regression source.
- **drop unused composition** — not permitted: the composition is oracle
  product data; every admitted-legacy row is real product surface.

## Conclusion

No cheap bounded fix survives oracle-fidelity review: the regression is the
cost of the wave making the real composition actually run — dominantly one
structural Node.js compatibility process (real pressure ~12.7 MiB, ps-RSS
attribution 43.5 MiB) plus GPU/text working set in the shell. The honest
levers remaining are structural and large: (1) migrate more legacy rows to
native factories so the bridge can eventually retire, and (2) decide whether
the 150 MiB budget is a ps-RSS budget (in which case every spawned process
pays ~30 MiB of shared-page attribution) or a physical-footprint budget
(under which the whole app already sits at ~69 MiB). Both decisions exceed
this lane's scope.
