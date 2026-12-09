# Plugin load mode (EAGER / LAZY)

The oracle imports and applies every enabled plugin's Host half at startup.
Lazy activation (WALLS Wall 7) is an optimisation on top of that and must not
be observable, so the classifier is built to keep plugins eager unless proven
otherwise.

## What is recorded (plugin-tier-index, schema 2)

Per package with a Host entry:

- `load_mode`:
  - `eager`: load at startup, exactly like the oracle.
  - `lazy_candidate`: the static scan found no boot evidence, and the package has entry points of its own (commands, tools, model providers or route prefixes). It is still loaded eagerly.
  - `lazy`: reserved for a recorded activation trace. The scan never sets it.
- `boot_evidence`: why the package stays eager.
  - `event-hook`: subscribes to `x/y` events.
  - `interceptor`: `.intercept`, `registerInterceptor` or `registerMessageProjection`.
  - `timer`: `setInterval` or cron.
  - `watcher`: file-system watchers.
  - `listener`: `createServer`, a WebSocket server, `process.on` or `.listen(<port>)`.
  - `service-provider`: `.provide('…')`, `.plugin(` or `.effect(`.
  - `global-patch`: prototype or `globalThis` assignment, or loader patching.
  - `index-inject`: pushes Web client index rows at boot.
  - `opaque`: `eval`, `new Function`, a dynamic `import()`, or Host source the scan could not read.
  - `no-entry-point`: nothing that could wake it.
- `always_load`: the user's per-plugin override. Carried across refreshes.
- `promoted_eager`: a runtime promotion after boot-dependent behaviour. Carried across refreshes and kept when the version changes.

`effective_load_mode()` returns eager whenever `always_load` or `promoted_eager` is set.

## Why the scan only vetoes

A lexical scan can prove a hook is present. It cannot prove a hook is absent:
bundlers rename `ctx`, and code can build event names dynamically. Matching
code therefore keeps a package eager, while a clean scan yields only
`lazy_candidate`.

`lazy` will come from an on-device trace of what `apply()` did during a normal
eager load. A package qualifies only if every recorded registration can be
replayed. Plugin code under `client/` and `client.*` files is excluded, because
the Node worker never loads it.

## Behaviour today

Unchanged: every row still activates at boot
(`activate_with_bridge_provider`). The fields are data only.

## Still to build before anything loads lazily

1. An activation trace in the node worker that wraps `ctx` during `apply()`, keyed by digest.
2. A persisted registration snapshot (tool schemas, slash commands, model picker rows, settings entries). The host replays it so that entry points are visible before the plugin loads, as they are in the oracle.
3. A deferred-row path in the loader, plus promotion on observed boot dependence.
4. Idle teardown. Deferred from v1: an activated plugin stays loaded, because unloading drops in-memory state.

## Measured split

Measured on 2026-12-08 over the installed third-party packages on the test VM (4 packages):

| package | mode | evidence |
|---|---|---|
| @michengai/dsh-codex-ui | eager | event-hook, service-provider, no-entry-point |
| dsh-claude-style | eager | event-hook, timer, listener, service-provider, opaque, no-entry-point |
| dsh-liang-skin | eager | service-provider, no-entry-point |
| dsh-wallpaper-engine | eager | timer, listener, service-provider, no-entry-point |

A market-wide split was not measured. The committed market scan data holds only
aggregate counts plus a per-repo bucket and dependency tags, and no per-repo
Host source or signals were kept. Producing the split needs a new scan, which
the never-rescan rule forbids unless the user lifts it.

## Corpus findings and classifier v5 plan (2026-12-08)

State of the code: no app code reads `load_mode` / `effective_load_mode` /
`needs_node_at_boot`, and nothing writes `promoted_eager`. The lazy loader,
runtime promotion and registration-snapshot replay are designed here, not built.
A smarter classifier changes app behaviour only once the loader consumes it.

Rescan v1 (stopped at 3,250 of 29,454 repos, ~9.9 GB): 4,321 package.json
dirs, 4,270 eager / 51 lazy-candidate. The figures are contaminated and must not
be quoted as plugin accuracy:
- 1,642 "eager with no evidence" are `load_mode` returning Eager whenever the host
  entry is absent. They mix non-plugins (fixtures, vendor/, examples/,
  node_modules.bak), plugins whose built dist/ or lib/ is not committed or was
  over the 1 MiB filter (these must stay eager), and true client-only plugins.
- 461 are eager on `no-entry-point` alone. Sampled false alarms: dsh-maze
  (`export function apply(): void {}`) and dsh-chat-ux (built apply is empty;
  its own comment says the host half only declares a settings schema). Both also
  carry `dsh.bundle.patch`, so their real rows live in cordis.patch.yml.

Plan (no rule changes until the corpus can score them):
1. Rescan v2 records raw facts, not only the verdict: plugin markers (`dsh`
   field, `dsh-plugin` keyword), declared host entry and whether it exists,
   blobs dropped by the size filter, per-rule hits, commands/tools/providers/
   routes found, `apply` shape, bundle-patch rows. Dedupe forks by digest.
   Load mode becomes a pure function over facts, re-scored offline.
2. Candidate classes, each gated by adversarial fixtures:
   - ClientOnly: a genuine plugin with no host entry declared (not missing).
   - HostInert: empty `apply`, no top-level side effects or side-effect
     imports, no class/default-object plugin form, no inject-driven behaviour.
     Classified per mounted bundle-patch row, not per package main. Whether the
     settings schema needs a one-time module load (snapshot) is to be confirmed
     against the oracle settings service and the bridge's inspect_plugin.
3. service-provider and event-hook policy stays unchanged until the loader's
   proxy and replay exist; record the names as facts only.
4. "Never wrongly lazy" is scored against what first-party and installed rows
   actually register in the worker at activation, never by running downloaded
   code.
5. A new LoadMode variant bumps SCHEMA_VERSION and CLASSIFIER_REVISION; re-pin
   ~/rescan/bin/classify_package after every classifier change.

## Classifier v5 (schema 3, revision 5)

New verdicts, each set only on proof:

- `host_inert`: the Host entry, with comments removed, holds only an empty
  `apply`, a string `name` and ESM/CJS boilerplate, and imports nothing.
  `inject`, `Config`, class or default-object forms, imports, templates or any
  other statement disqualify it. A loader may skip importing the code, but must
  keep the plugin row: `dsh-cordis-client-runner` keeps an empty `apply` so its
  row appears in the Loader.
- `client_only`: no declared or default Host entry, and a Web client entry exists.
- `missing-host-entry` evidence: `main`/`exports` names a file that is absent
  (an uncommitted build). The package stays eager.

Measured on the 340 first-party packages bundled in DSH.app: 269 eager,
56 host_inert, 15 lazy_candidate. A manual read of the non-`client-ui` inert
verdicts (cordis-client-runner, session-inspector, message-quotes) found that
every one is an empty Host half, and their source comments confirm it.
Adversarial tests cover a module-level timer, side-effect imports, `require`,
global patches, `inject`, `Config`, class/default-object plugins, and comment
markers inside strings that hide code.
Not yet done: per-rule fact output for the market rescan, which needs the
rescan download to be approved.

## Classifier v6 (schema 4, revision 6)

- Host import graph: boot evidence now counts only files that the Host entry can
  load, followed through `import`, `export ... from`, `require`, `import()` and
  relative script paths at any depth. Scripts, tests and fixtures that the entry
  never loads no longer make a package eager. If any part of the graph cannot be
  followed (an unresolved relative import, a `#` import map, a native `.node`
  file, `worker_threads`/`child_process`/`fork`, or more than 2000 files), every
  Host file counts as before.
- `side-effect-import` evidence: `import 'pkg'` of a dependency keeps a Host
  eager, because its load-time effects are not scanned.
- Client halves get `client_load_mode`: `none`, `inert`, `deferred_candidate`
  or `eager`, with `client_evidence`. Deferred requires that every slot be
  `surface_open` or `on_demand`, and that there be no declared slot, shell
  mutation, page effect, index inject, `immediately` flag, listener, timer,
  observer, socket, event hook, service (`.provide(`/`.plugin(`), global patch
  or dynamic code. `.effect(` is not client service evidence: in client code it
  wraps register-and-dispose work.
  The oracle imports every client half at boot (`boot.ts`); `immediately` only
  marks stage-one prefetch.

Bundled first-party (340): host 269 eager / 56 host_inert / 15 lazy_candidate
(the bundles are single files, so the import graph changes nothing there).
Client: 237 none / 99 eager / 4 deferred_candidate. All four are settings pages
(settings-agent-loop, settings-plugin-inventory, settings-plugins,
settings-shell).

## Market rescan with v6 (29,454 repos, 35,169 packages, 31 clone failures)

Host: 31,467 eager / 2,565 host_inert / 1,118 lazy_candidate / 19 client_only.
Client: 18,737 eager / 15,464 none / 965 deferred_candidate / 3 inert.
About 30 GB was fetched; nothing was installed or run.

Hand audit of a seeded sample that was cloned again (seed 11):
- host_inert 12/12 correct. Each is an empty `apply`, and most say so in their own comments.
- lazy_candidate 12: 10 do their work only inside tools or routes. 1 has a
  caveat: spire-ctl exports a `Config` schema, so a lazy loader must surface
  the schema (and pass config) without applying the plugin. 1 could not be
  verified by reading (qwen-image-generate, 111 KB).
- deferred_candidate 10/10 render only on settings or config surfaces, or on
  an on-demand tool view (dsh-imgview: the loader must mount it when a
  `show_image` tool call is rendered, including a restored one).
No sampled verdict hid boot-time work. The sample is small: 12/12 bounds the
true inert rate only to about 74% or more at 95% confidence.

## Loader phase 1: inert rows mount without importing (built)

- In the Loader's `resolve()`, before it inspects (and so imports) a legacy row,
  it calls `JsBridge::inert_module`. The worker resolves the row's specifier to
  the exact file `activate` would import (`resolveEntry`, with the same
  `resolveSpecifier`, no import), and the activation policy re-proves that file
  with `tier_index::inert_host_module`. The stored index is not trusted, so a
  stale index, a subpath row or a resolution difference cannot cause a skip.
- A proven row still mounts as a `JsBridgePlugin` row with its `disabled` and
  injection checks; only the import, apply and capture mirroring are skipped.
- A module whose syntax its scope cannot load (CommonJS in an ES module
  package or `.mjs`, ESM in `.cjs`) is still imported, so its import error is
  reported as the oracle reports it.
- Installed by `SessionPersistenceBridgeProvider`.
  `DSH_NATIVE_LAZY_LOAD=off` (or `0`) restores importing every row.
  `NodeJsBridgeDiet` forwards the call.
- Packaged-app proof (native-cs, test rows that have since been removed): an
  inert row logged "row mounted without importing its module: proven inert"
  and counted as active (184). With the switch off, the same file was imported.
  An eager row that writes a marker on import was imported both ways. With the
  loader on and off, the first-party mount-failure list was identical.
- First-party gain is zero: the desktop app already binds its 68 UI-only
  first-party rows to native stubs by a name list (`browser_surface_package`).
  Phase 1 generalises that list to any proven-inert package (2,565 in the
  market scan) and to plugins an agent writes.
- Open: `resolveEntry` starts the Node worker. A profile whose only legacy
  rows are inert would still start it; resolving in Rust would avoid that.
- Next phase: lazy_candidate rows need registration snapshots (tool schemas,
  commands, routes, Config) replayed as stand-ins that activate the row on
  first use.

Phase 1 follow-up checks:
- ESM syntax in a typeless package: the bundled Node v24.22.3 imports it with
  only a MODULE_TYPELESS_PACKAGE_JSON warning, so skipping it hides no error.
- Client half of a skipped row: the client roster is seeded from the
  successful-activation snapshot (`activate_dynamic_client_entries`). A skipped
  row records a successful legacy activation with the same specifier and
  base_url, so its client half is still discovered. This was confirmed by
  reading the code, not yet by a packaged run with a client probe.
- Cost on the stock first-party profile (3 runs each, `activation started` to
  `activation settled`): on 932/818/828 ms, off 818/818/819 ms. That is about
  10 ms slower at the median, for no first-party gain: one `resolveEntry`
  round-trip per legacy row (58). Calling `resolveEntry` only for rows the
  index already marks host_inert (still re-proved) would remove that.
- Skipped rows still log "running legacy module" and count as legacy in the
  activation diff.

## Loader phase 2: lazy candidates load on first use (built)

- Record. After an eager activation, `record_lazy` keeps a snapshot when the
  row registered only tools and commands: no services, no other captures, no
  routing scope, no `when` predicate, and zero other worker effects. The worker
  now counts `otherEffects`: disposers that are not a tool or command
  registration or loader bookkeeping, so `ctx.on`, `ctx.effect` and injections
  disqualify a row.
- Key. `<row>#sha256(store version, app version, lazy_candidate_digest, row,
  specifier, config)`. `lazy_candidate_digest` re-runs the classifier on the
  exact file the worker would import, requires `lazy_candidate` and a fully
  known reachable import graph, and hashes package.json plus every reachable
  file. Any edit changes the key and the row records afresh. The store is
  `<profile>/plugin-lazy-snapshots.json` (version 2), written atomically, with
  one live key per row.
- Defer. When a row has a snapshot, the Loader mounts it from the snapshot:
  stand-in tools and commands with identical names, descriptions, schemas and
  flags, whose callback ids route through a per-row target. The first
  invoke, render, presentation-meta or command call activates the real module
  once (single flight), maps each stand-in to its live callback and forwards.
  Disposing the row disposes the late activation.
- Promote. If late activation fails, or registers differently from the
  snapshot, the key is promoted: it is never recorded again and the row loads
  eagerly from the next boot. The call that found the mismatch is still served
  by the live module.
- Prefilter. Bundled first-party rows (an `@deepseek-ai/` specifier or a path
  under `node_modules/@deepseek-ai/`) and rows the tier index marks eager or
  client_only skip the probe. The first-party skip also keeps the 15 bundled
  lazy_candidate packages eager: first-party deferral would need its own
  proof. In claude-lazy the tier index holds 0 plugins, so the index filter was
  not exercised there. One lazy-on boot logged exactly two entry probes, both
  for the test row (the inert check and the snapshot lookup each resolve it). Rows with no recorded snapshot skip the
  entry resolution and digest. `DSH_NATIVE_LAZY_LOAD=off` turns phases 1 and 2
  off.
- Packaged proof (claude-lazy, a copy of native-stock, with test package
  `dsh-probe-lazy`, which writes a marker on import and on call):
  - The record boot imported at boot and stored one snapshot.
  - Deferred boot: "row deferred: stand-ins mounted from its snapshot"; no
    import at boot; the model saw and called `probe_lazy_echo`; the import
    marker matches "deferred row activated on first use" to the millisecond,
    22 to 33 s after boot settled; the reply was `echo:hello42`.
  - Switch off: imported at boot, no deferral line, same reply path.
  - Mismatch control: the stored description was edited. The first call still
    answered, the log said "registered differently when loaded late; promoted
    to eager", and the next boot imported at boot.
- Unit tests: a pure tool plugin qualifies; `ctx.on`, `ctx.effect`, a `when`
  tool and a plugin that registers nothing do not (cordis). The digest tracks
  an imported file and becomes `None` when a timer makes the package eager
  (plugin-inventory). A new key retires the row's older snapshot and
  promotion, and the store persists (app-boot).
- Cost (claude-lazy, `activation started` to `activation settled`, 6 cold boots
  each, alternating): medians on 1037 ms, off 1025.5 ms, so +11.5 ms. The
  phase 1 goal of removing its ~10 ms is not met. Two later sets were taken
  while a macOS service (systemstatusd, ~80% CPU, load average ~6) was busy
  and spread over hundreds of ms, so they show neither a gain nor a cost. Before the
  first-party prefilter and the has-snapshot check it was about +30 ms, and
  before that about +150 ms (a classifier digest per row). This home has no
  heavy lazy candidate, so the gain is not measured yet.
- Found, not fixed here:
  - The classifier calls a module with a top-level `appendFileSync` a
    lazy_candidate, so top-level calls are not proven side-effect free. A
    deferred row moves such work to first use. Goal 8's verdict audit must
    sample this.
  - Tools without `output.render` get `{content: null}` from the worker, which
    the mirror rejects. The oracle makes `output.render` mandatory, so this
    matches a contract violation, but the error surfaces only at call time.
  - Warm-start stall (see FLEET-STATUS): a launch on an empty landing page can
    wait forever for the backend's `ready`. It predates phase 2: the Dec 7
    binary stalls on its 2nd and 3rd warm launches too. The harness forces a
    cold boot with a fresh `DSH_BENCH_NONCE`.
- Re-proved after rebasing onto the composer, sidebar and model-discovery
  commits: deferred and switch-off turns both answered `echo:hello42`, the
  deferred one importing on first use. The test package, its snapshot and the
  markers were removed afterwards.
- Known gap: inside the worker, `ctx.tools.get/has/list` read worker-local
  registrations, so another legacy plugin cannot see a deferred tool until
  its first call. Native Rust tools are already absent from that view.
  Closing this needs worker-side stand-ins that forward to the late
  activation.
- Unproven: command stand-ins. No test or packaged run invokes a command
  through a placeholder; the tool path is proven.
- Open: snapshots do not yet cover web routes, prompt sections or agent
  presets; the client half of a deferred row is still seeded from its record
  boot only.

## Client-half deferral in the slim runtime (built, 2026-12-09)

Scope: the GPUI slim plugin runtime (`apps/web/src/gpui-bridge.ts`) only. The
full Web client and the browser Web client still import every half at boot:
their live graph stream (client-hmr) re-syncs the Host graph and would re-add
held rows.

- The native shell reads `client_load_mode` from the installed tier index
  (`plugin_index_native::client_deferral`) and passes three lists in the
  runtime page's fragment (`#inert=…&settings=…&idle=…`), so boot never waits
  on a round trip. Missing index, stale schema, unknown package, bundled
  `@deepseek-ai/` rows and `DSH_CLIENT_DEFER=off` all mean eager.
- `inert`: never activated. `deferred_candidate` whose every slot is
  `settings.section`: activated when the settings page first asks for its
  sections (the only reader of that slot). Other `deferred_candidate`
  (plugins-page slots, other `settings.*` slots, right-sidebar tabs, main
  pages, context menus, workspace): activated 1.5 s after the runtime paints,
  because their entries exist only once the half is applied and no cheap
  open signal reaches the runtime for them.
- The boot graph drops held rows, closed over `inject` and `external` edges: a
  held row that a live row requests stays live. Each wake re-syncs
  `modules.entries` to the slim graph minus what is still held, so every sync is
  a superset of the last. Batch URLs still carry every factory: held halves are
  not activated; they are still fetched.
- This is a static verdict, not trace-confirmed. A boot hook the scan misses
  would not run until its wake. Goal 8's audit measures that rate.
- `entries.sync` is not side-effect free: it retries every entry whose fiber is
  FAILED (re-running its `apply`). Healthy entries are untouched. The bridge
  logs `entries.state` failures after each stage.

Packaged proof (`tools/vm-harness/g7_probe.sh`, claude-lazy copy, six
fixture halves; second launch, after boot refreshed the index; Settings opened
through the More menu at about 9 s):

| Half | Verdict | Deferral on | `DSH_CLIENT_DEFER=off` |
|---|---|---|---|
| footer (`sidebar.footer.action`, opening screen) | eager | boot, 1213 ms | boot, 1175 ms |
| eager control (keydown listener + settings section) | eager | boot, 1213 ms | boot, 1175 ms |
| inert (`export function apply(ctx) {}`, plain ES module) | inert | never (held after both wakes) | boot (activated, no failure) |
| right-sidebar tab | deferred_candidate | idle, 2775 ms | boot, 1175 ms |
| plugins-page slot (`plugins.detail.probe`) | deferred_candidate | idle, 2776 ms | boot, 1176 ms |
| settings section | deferred_candidate | settings opened, 9151 ms | boot, 1175 ms |

Each half applied exactly once in both runs, and no stage reported a failed
entry. The deferred settings section appeared in the settings nav after the
open (screenshot of the earlier five-fixture run). The inert half carries no
apply marker (one would make it not inert): its proof is its absence from
every activated list with deferral on, and its activation without failure with
deferral off.

Not proven: the `external` closure (no fixture has a live half requiring a
held one); a stale verdict on the first launch after a package changes outside
the manager (the client side has no digest guard; the host side has one).

Found, not fixed: the inert proof never fires on a client half in
registration form (`window.__ModuleLoader__.load({factory})`); the wrapper
reads as an unplaced contribution. The one market bundle inspected
(dsh-claude-style) ships in that form, which is consistent with the v6 rescan
finding only 3 inert client halves out of 35,169 packages. The same
`apply(){}` as a plain ES module classifies inert. Goal 8 should decide
whether to unwrap the registration before the inert proof.

## False-lazy audit of the v6 classifier (measured, 2026-12-09)

This audit asks how often the classifier relaxes a package that should have stayed eager. The definitions were fixed in advance in `tools/vm-harness/g8/DEFINITIONS.md`:

- A **host_inert** row is false if importing or applying it has any effect, or if it exports something the host uses, such as a Config schema.
- A **lazy_candidate** row is false if it has a top-level effect, or if its apply does work the lazy snapshot does not stand in for: listeners, timers, `ctx.on`/`provide`, routes, prompt sections, agent presets, skills, or any call that is not a registration.
- A **deferred_candidate** client half is false if its load does anything beyond registering slots on surfaces that open later.
- A **client_inert** row is false on any effect.

**Sample.** The sample was drawn stratified with seed 8 from the v6 market rescan. 223 packages were re-cloned read-only and re-classified with the same binary, then the clones were deleted.

**How each package was judged.**

1. An independent TypeScript-parser auditor (`g8_audit.cjs`, 10/10 on controls) cleared only packages it could prove syntactically.
2. Every package the auditor flagged was judged by hand, reading its apply body and grepping it for effects.
3. 20 packages the auditor had cleared were also read blind. All 20 were genuinely empty `apply` functions.

Each verdict has its own row in `tools/vm-harness/g8/adjudication.jsonl`.

**Headline (the pre-registered definition, which is the strict one).** v6 relaxes at least **16.1%** of all relaxed rows when weighted by population. The visible/strict split below was added after the definitions were fixed. A *visible* false is a contribution that deferral would drop or delay: a prompt section, route, skill, adapter, tool restriction or theme override. A *strict-only* false is a side effect at apply that the user does not see, such as `mkdir`, opening a database or log lines.

**Every rate here is a lower bound.** The first hand pass found 19 of the 27 visible lazy falses; the other 8 surfaced only when v7 flipped them. That puts hand-pass recall at about 70%. The deferred pass was lighter still. D13 (an `inject(['commandUi','sessions'])` body at apply) and D23, D31, D34 and D62 (top-level or no-apply bundles) were not read in full before the clones were deleted. The ledger marks each of these rows `examined: partial`.

### Results for v6 (exact Clopper-Pearson 95% intervals)

| stratum (population) | n | false (strict, pre-registered) | of which visible |
|---|---|---|---|
| host_inert (2,565) | 80 | 0 (0.0–4.5%) | 0 |
| lazy_candidate (1,118) | 70 | ≥31 = 44.3% (32.4–56.7%) | ≥27 = 38.6% (27.2–51.0%) |
| deferred_candidate (965) | 68 + 2 unverifiable | ≥18 = 26.5% (16.5–38.6%) | ≥2 = 2.9% (0.4–10.2%) |
| client_inert (3) | 2 + 1 unverifiable | 0 | 0 |

The combined rates are weighted by population across all four strata:

- Strict: **≥16.1%**.
- Visible: **≥9.9%**.
- Visible, counting the two unverifiable deferred halves as false: **≥10.5%**.

The auditor missed 8 of the 27 visible lazy falses. It treats class constructors as apply, does not allowlist `defineTool`, and caps evidence at 6 flags. Each false row in the ledger has its reason recorded.

### Fix: classifier v7 (schema 5)

- The new host boot evidence `uncovered-surface` matches:
  - `systemPrompt.section/context/append/add/register(`
  - `webServer`, `registerRoute(`, `fetch.register(`, `route(s).register/add(`
  - `agentPresets.add/register/define/install/provide(`
  - `skills.register/registerProvider(`
  - `tools.restrict(`
  - `registerAdapter(`
- The new client evidence `theme-override` matches `.overrideTokens(`.
- Two tests cover these. A plugin that only registers tools stays lazy.
- All 31 crate tests pass, and `dsh-native` builds.

These are in-sample re-checks of the same 223 packages:

| | v7 |
|---|---|
| visible lazy falses found by hand (independent check) still lazy | 0 / 19 |
| the 8 found by v7 itself | circular, so not counted as evidence |
| strict-only lazy falses still lazy | 3 / 4 (L30, L52, L57 stay lazy) |
| deferred visible falses still deferred | 0 / 2 |
| deferred strict-only falses still deferred | 16 / 16 (styles, locale, prefs reads; deferral only delays them) |
| benign rows moved | 0 (lazy 39, deferred 50). Partly circular: benign was judged with v6 evidence. |

**This is not a population estimate.** The v7 patterns were written after reading this sample, so the numbers above are optimistic.

**Not proven or not covered:**

- No packaged-app proof for v7: no index was regenerated at schema 5 in `DSH.app`, and no `systemPrompt.section` fixture was shown loading eagerly.
- No v7 market rescan: the populations 2,565 / 1,118 / 965 are v6 counts. Goals 9 and 11 must run on a v7 index.
- A held-out sample is still needed to measure v7's real false-lazy rate.
- L52 (`installCli` at apply) and L57 (throws on bad config at apply) are labelled strict-only; either could reasonably be called visible.

- A dynamically built surface name, such as `ctx[name].register`, still escapes the patterns.
- Strict-only effects stay classified as lazy or deferred on purpose: deferring them delays those effects but loses nothing the user sees.
- The three unverifiable rows: `entry not found` for two deferred halves, and one client_inert row with no entry.

## Market plugin compatibility sweep (goal 9, measured 2026-12-09)

**Method.** The definitions in `tools/vm-harness/g9/DEFINITIONS.md` were committed in 988296e6d before any sampled row ran. They were amended twice, each amendment recorded in the file with its reason.

- **Sample:** seeded with 9 and stratified on the v7 rescan, which covers 35,098 packages in 29,416 repos.
- **Install:** each plugin was installed with sandboxed `pnpm add --ignore-scripts` into a clonefile copy of the test home. All 115 installs recorded the commit pnpm resolved.
- **Runs:** each plugin ran in the oracle desktop host and in the packaged `DSH.app`, with an observer dumping loader entry states on both sides.
- **Attempts:** 134 rows were tried, giving 115 valid. 19 were invalid:
  - 14 declare no `dsh.bundle`;
  - 4 failed `pnpm add`;
  - 1 oracle run produced no observer dump.

**Result.** Exact Clopper-Pearson 95% intervals. Client halves are not compared, because the oracle harness is host-only.

| stratum (v7 frame) | compatible | neither app loads it | compatible where the oracle activates every host entry |
|---|---|---|---|
| eager (30,924) | 53/55 = 96.4% (87.5–99.6%) | 16 | 31/32 = 96.9% (83.8–99.9%) |
| lazy_candidate (654) | 23/25 = 92.0% (74.0–99.0%) | 4 | 19/20 = 95.0% (75.1–99.9%) |
| host_inert (2,541) | 15/15 = 100% (78.2–100%) | 1 | 14/14 = 100% (76.8–100%) |
| deferred_candidate (961) | 14/15 = 93.3% (68.1–99.8%) | 2 | 12/13 = 92.3% (64.0–99.8%) |
| client_only (18) | 5/5 = 100% (47.8–100%) | 1 | n/a |
| **pooled** | **110/115 = 95.7% (90.1–98.6%)** | 24 | **76/79 = 96.2% (89.3–99.2%)** |

Weighted by v7 stratum population, 96.5% are compatible, and 96.9% of the rows where the oracle activates every host entry.

- 15 host-inert entries mounted without import on native and counted as active, as the definitions allow.
- "Neither loads" rows are broken or version-gated plugins that both apps refuse.

**The five incompatible rows, with causes.** In every case `DSH_NATIVE_LAZY_LOAD=off` gives the same result, so none is caused by the loader.

1. **dsh-ctxfold** (lazy) fails only in native with "unsupported JSON schema".
   - The plugin's `require("@deepseek-ai/dsh-tools")` reaches the real `defineTool` through native's resolution loader, and that `defineTool` rejects the plugin's output schema.
   - In the oracle the require falls back to the plugin's identity function. *Cause: module resolution.*
2. **dsh-helloworld** (deferred) activates, but its skills directory expression fails in native: the plugin cannot resolve its own package name. *Cause: module resolution.*
3. **fork-tree** (eager; claude-code-mode `reference/dsh-session-fork-tree`) is active in the oracle. Native has no fiber and logs nothing. *Cause: not yet traced.*
4. **dsh-ultracode**'s `unavailable` fallback entry is skipped by the oracle. Native applies it, and it fails because the "standard" preset is not declared. *Cause: a disabled-condition or preset-declaration difference.*
5. **dsh-plugin-auto-update** fails in the oracle ("cannot get property root without inject") but runs in native. *Cause: native does not enforce inject for `root`; it is more permissive.*

A sixth flagged row, dsh-clawshell, differs only in its client half, which is excluded by definition.

**Message bug, no outcome change.** For version-gated bundles, native prints "package is not installed and no native embedded bundle exists" (`rust/apps/dsh/src/runtime_boot.rs:259`), where the oracle names the version gate.

**Not covered:**
- Client-half parity: the oracle harness runs no web client.
- Tool parity: native's JS tool view omits natively registered tools.
- Tool execution: no tools were invoked.
- Reserve rows are kept back for the out-of-sample re-check after fixes.

## Item 1: compatibility mode is the default (2026-12-09)

- **Default.** Market plugins now load eagerly in the Node host, as the oracle loads them
  (21320f799). Set `DSH_PLUGIN_LOAD_MODE=classifier` to restore the tier-index policy that skips
  proven-inert rows and defers lazy candidates; `DSH_PLUGIN_LOAD_MODE=compat` forces the default.
  The older `DSH_NATIVE_LAZY_LOAD=on` still selects classifier mode when `DSH_PLUGIN_LOAD_MODE` is
  unset. Product (`@deepseek-ai/`) rows are never deferred in either mode.
- **Fixes from the goal 9 mismatches.** `!!js` config expressions are anchored at the profile
  directory (d09478994, fixes dsh-helloworld); a bundle refused by the version gate prints the
  loader's reason (f92c26aee); the worker's `tools.register` refuses tools without
  `output { schema, render }`, as the oracle does (322ddc252, fixes dsh-hello-publisher).
- **Out-of-sample recheck.** 30 reserve rows: 19 of 20 valid rows matched the oracle; the one
  mismatch (hello-publisher) is fixed and re-run on the packaged app.
- **Open causes.** ctxfold (oracle-side require race, not emulated), fork-tree (no JS
  `sessionController`, goal 10), ultracode (worker loader view lacks config, on-demand loader).
  Details: `tools/vm-harness/g9/causes.md`.
