# Memory Boot Explosion — Root Cause and Bounds

Lane: `devin/vm4rem-memory-boot-explosion` at central `9d58bf73`.
Mandate: P0 — the isolated debug desktop host boot grew beyond 8 GiB RSS
before readiness (first observed by the gpui-signin lane); shell process tree
must stay under 150 MiB with no idle growth across 5 minutes quiescent.

## Reproduction

`memory-rss-harness --allow-debug --measure-only` against debug `dsh-gpui` +
`dsh` binaries: the shell stayed flat at ~95 MiB while the `dsh desktop-host`
child climbed 250 MiB -> 722 -> 2083 -> 2833+ MiB within 48 seconds of boot
(`vmmap`: 7.6 GiB in MALLOC_SMALL, physical footprint peak 8.2 GiB), and the
`node` JS-bridge worker climbed past 1.1 GiB in parallel. The backend never
reported Ready: boot is stuck inside legacy plugin activation the entire
time.

## Root cause (wire-tap evidence)

Sampling the host showed the boot task inside
`NodeJsBridge::activate_plugin -> serde_json::from_value::<WorkerResponse>`,
deserializing one gigantic activation frame. A wire tap on the bridge
protocol (stdin/stdout NDJSON tee) then showed the exact amplification:

```
request  id=7   activate len=2507
request  id=25  activate len=5995
request  id=41  activate len=39353
request  id=52  activate len=416015
request  id=63  activate len=1621656
request  id=72  activate len=5239174
response id=47  len=301607
response id=57  len=1205787
response id=63  len=3617535
response id=79  len=10852519
response id=84  len=32557347
```

1. Legacy JS plugins `ctx.provide` service instances — class objects whose
   enumerable state includes `ctx`, which references every other service,
   which references their own `ctx` (instance -> ctx -> registry -> instance
   meshes).
2. The worker's bridge serializer expanded these graphs per reference path.
   Path-based cycle detection (WeakSet deleted after recursion) stops only
   strict cycles, not acyclic shared references, so densely cross-referenced
   meshes expand combinatorially.
3. The expanded projections are published onto the native runtime context and
   then carried in the `scope.services` of every subsequent eval/activate
   request, so each activation inflates all later ones — quadratic traffic
   growth across the ~223-row composition. By the fourth dozen activations
   single frames carried tens of megabytes and the trajectory towards 200+
   rows is multi-giB in both processes. Activation never completes, so the
   backend never becomes ready.

In the TypeScript oracle none of this exists: plugins share one process, so
services are live object references and no serialization ever happens. The
worker already reproduces that in-process sharing through its own
`serviceRegistry`; the JSON publication is the migration's cross-runtime
projection and must therefore be bounded to what can cross a process boundary
faithfully: plain data.

## Memory decisions

1. **Plain-data projection** (`sanitizeJson` in
   `crates/cordis/src/js_bridge/node_worker.rs`): values crossing the bridge
   in either direction are plain-data projections. Non-plain objects (class
   instances) collapse to null, exactly as functions and cycles already did.
   Service *presence* is unaffected — the key is still published — and inside
   the worker plugins keep sharing the live objects through the service
   registry, which is the oracle semantics. Native consumers only ever read
   small data facts (`profileContext`, startup facts), which are plain
   objects and publish in full.
2. **Node budget**: as a backstop for combinatorial expansion of *plain*
   data meshes (acyclic shared references), one `sanitizeJson` call expands
   at most 16384 object/array nodes; beyond the budget remaining subtrees
   collapse to null, the same lossy semantic the existing depth-32 cap
   applies.
3. **Frame budget**: the host-side bridge reader accumulates at most 32 MiB
   per newline-delimited frame (two orders of magnitude above the largest
   legitimate bounded activation report) instead of buffering unbounded
   lines. An overlong frame is a transport fault handled exactly like worker
   death: pending requests fail and the caller retires the worker. Before
   this bound, one runaway frame multiplied the worker's own explosion into
   the host through the read buffer plus the parsed `serde_json::Value`
   tree — the 8 GiB host-side RSS.

## Regression coverage

`crates/cordis/src/js_bridge/mod.rs`:
`js_plugin_providing_densely_shared_service_mesh_completes_activation_bounded`
mounts a plugin providing a 3^24-expansion object mesh plus a small plain
data service. Pre-fix the sanitization does not complete (15 s timeout in a
plain-node red check); post-fix activation completes in ~0.2 s with the small
data service fully intact and the mesh projection bounded.

## Verification evidence

Fixed binaries, same harness (`--allow-debug --measure-only`, debug profile,
5-minute measurement window), 2026-11-28 macOS arm64:

- `backend_ready` PASS — the desktop Host reports Ready; pre-fix boot never
  completed activation at all.
- `quiescent_growth` PASS — **-15.7 MiB across 303 samples over five minutes**
  quiescent: memory settles downward as the worker GCs boot garbage; there is
  no idle growth. Nehal's 5-minute quiescent criterion is met.
- `process_tree_cleanup` PASS — no shell/Host process remains after teardown.
- Bridge wire traffic after the fix (same wire tap): max request frame 4.2
  KiB, max response frame 1.7 KiB across 830 frames and 99 activations — pre-
  fix frames reached 5.2 MiB (requests) and 32.5 MiB (responses) and were
  still accelerating when the boot was killed.
- `whole_app_rss` remains over the 150 MiB ps-RSS budget (peak 317 MiB during
  the boot ramp, 242 MiB steady at quiescence: shell 103, host 59, node
  worker ~80). This is not the explosion and not idle growth: it is the
  wave-14 composition genuinely activating ~99 legacy plugins inside the
  bridge worker, i.e. real product working set that in the oracle lives in
  the host process itself. The audit's documented budget decision (ps-RSS
  attribution vs physical footprint, plus structural Node floor) remains the
  open lever and still exceeds this lane's scope; note the audit's numbers
  predate wave-14, which is why its node bridge measured 43 MiB — most legacy
  rows were not yet activating then.

Pre-existing unrelated test skew observed in `dsh-boot-app-boot` (two
failures in files this lane never touched:
`native_factories_are_never_legacy_admissions` — a native/legacy double
admission introduced by wave merges — and
`unicode_only_syntax_is_not_portable_flagless`). All 14 `dsh-cordis` tests
pass, including the new mesh regression test.
