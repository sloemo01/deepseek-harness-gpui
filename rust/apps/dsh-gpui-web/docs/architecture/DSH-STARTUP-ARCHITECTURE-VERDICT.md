# DSH native — startup, memory and plugin-UI architecture verdict

Branch read: `claude/inspiring-dirac-t3bb9n` @ `26834c2e`. Read/analyze only; nothing was built or run except `node -e 0` (20 ms warm on the M4 Pro VM).

Labels used throughout: **[code]** = read in the repo, **[measured]** = your numbers (handover table, memory dissection), **[est]** = my engineering estimate, to be confirmed by a spike before it becomes a gate.

---

## 0. Verdict in one page

| Target | Verdict | Real floor |
|---|---|---|
| Warm typing in 0.1–0.2 s | **Achievable.** It is the native first frame (157–166 ms today [measured]); the composer just has to exist in it. | ~110–160 ms |
| Cold (purge) typing in 0.1–0.2 s | **Impossible.** `process.start` alone is 217–224 ms after purge [measured], before `main` runs. | ~350–450 ms [est] |
| Real sidebar + transcript "near-instant" | Achievable warm at ~200–260 ms, only if the Host listens before any JS runs. | first frame + ~50–100 ms |
| Web-rendered plugin UI (custom composer, DOM mascots) at 0.1–0.2 s | **Impossible** on WKWebView. | ~250–450 ms warm, ~700–1000 ms cold [est] |
| Startup constant in number of *installed* plugins | Achievable, exactly. | — |
| Startup constant in depth of *visible* modification | Only for native marks and declarative contributions. Visible web surfaces cost per surface. | — |
| Host tree below opencode-rune's 242–278 MiB service | Achievable with flags alone (~150 MiB bare [est]); end state ~60–110 MiB. | ~35–45 MiB with no JS plugin live |
| 60–120 fps | Achievable; the risks are in the web-surface compositing path, not GPUI. | — |
| No daemon, no stale frames | Compatible with everything above. | — |

The three things that decide the outcome, in order:

1. **The plugin problem is not the startup problem.** `input.ready` is 1750 ms because the composer is constructed only after the Host's HTTP listener answers, and the listener opens only after *every* row has activated. Fix the ordering and input is ~160 ms regardless of what Node does.
2. **Node must leave the critical path entirely**, not get faster on it. Compile cache, parallel imports and bundling shave a 822 ms problem to ~300–450 ms; that still fails. Staged readiness plus lazy rows makes it 0 ms.
3. **The current web-surface design cannot scale to "all 131 slots".** Every surface is its own WKWebView that loads the entire plugin runtime page. Ten visible surfaces is roughly 10 WebContent processes. This breaks memory and startup at the same time and needs a redesign before any plugin-UI work is tuned.

---

## 1. What the code actually does today (this changes the plan)

The brief describes "a Node host". The branch is different, and better:

- **Three processes, not two** [code]: `dsh-native` (GPUI shell) → `dsh desktop-host` (Rust Host with native factories) → one Node "cordis worker" for *legacy* rows. `rust/apps/dsh/src/runtime_boot.rs`, `rust/crates/cordis/src/js_bridge/node_worker.rs`.
- **174 packages are admitted to the Node path** [code], `EXPLICIT_LEGACY_ADMISSIONS` in `rust/crates/boot/app-boot/src/units/u093a/inventory.rs`. 69 of them are `dsh-client-*` web-client modules, which a native GPUI shell has no use for at startup.
- **Activation is a serial fixed-point loop with a pipe round trip per row** [code], `activate_with_bridge_provider` in `rust/crates/vendor/loader/src/units/u101b/activation.rs`. Per legacy row: `resolve_disabled` → `inspect_plugin` (worker does `await import(target)`) → `mount_row` (worker `handleActivate` imports again and builds a context view). All awaited one at a time.
- **Every row re-serializes the whole loader entry list into its scope** [code] (`scope.services.insert("loader", {entries: …})`, then `hydrateBridgeLoaderEntries` in the worker). That is O(n²) JSON across ~174 rows. Part of your "822 ms of imports" is this, not V8.
- **No compile cache anywhere** [code]: no `enableCompileCache`, no `NODE_COMPILE_CACHE`. Worse, the 9,600-line worker script is written to a *randomly named* temp `.mjs` on every spawn (`tempfile::Builder … prefix("dsh-cordis-worker-")`), so it could never hit a path-keyed cache even if one were enabled.
- **The listener opens after full boot** [code]: `desktop.rs` awaits `boot_profile` (all rows), then composes the router, then `serve_until`. The shell (`bin/dsh-native.rs`, `bootstrap.rs`) shows a splash, polls a channel on a **100 ms timer**, and constructs `Hero` (where `input.ready` is marked, `app.rs:349`) only after `process.ready()`. The 100 ms poll alone adds 0–100 ms of jitter to every mark.
- **Plugin surfaces** [code], `platform/plugin_bridge_native.rs` + `ui-sidebar-browser/.../webkit.rs`: one hidden "runtime" WKWebView plus **one WKWebView per surface**, each with a fresh `WKWebViewConfiguration`, each loading `/gpui/plugin-runtime.html` **from the Host origin** (so no plugin pixel can precede Host readiness), in a `nonPersistentDataStore` (so WebKit has no HTTP or bytecode cache across launches). Measurement is polled through `evaluateJavaScript`. The startup probe is deliberately delayed 1200 ms.

Consequence: most of the 1750 ms is architecture (ordering, serial RPC, lifetime of the splash), not raw JS cost. That is good news, because ordering is cheap to fix and JS cost is not.

---

## 2. Q1 — Is the target physically achievable, daemon-free?

**Warm: yes, for native marks.** Warm `process.start` is 7 ms and first frame 157–166 ms [measured]. Nothing between those two points needs the Host. With the composer in the first frame, `input.ready ≈ first frame`. Getting first frame from ~160 to ~110–130 ms is ordinary work: signpost the 150 ms, defer the tokio multi-thread runtime, font registration, the single-instance claim and `init_ui` for non-visible panels until after first present.

**Cold: no.** Purge-cold `process.start` is 217–224 ms and first frame 761–786 ms [measured]. That is dyld mapping, code-signature page validation and page-in of your binary and of the frameworks' non-shared data, plus cold CoreText/Metal/WindowServer paths. No application architecture removes it; a daemon would, and you ruled that out. What you can do:

- Linker order file so startup-touched code is contiguous; `F_RDADVISE`/`madvise(WILLNEED)` on the startup range as the first instruction.
- Lazy-link everything not in the first frame (WebKit, AVFoundation/mic, PDF, sheets): `dlopen` on first use instead of load commands.
- One multi-call Mach-O for shell and Host (`dsh-native --host`), so the cold page-in is paid once and text pages are shared.
- Never exec Node on the cold critical path (its binary is ~100 MB of cold pages).

Honest cold floor: **process.start ~120–160 ms, first frame and typing ~350–450 ms** [est]. I would set the cold gate at 450 ms, not 200 ms, and state plainly that purge-cold is a lab condition; a realistic "first launch after login" sits between the two.

**True lower bound for Host boot.** Split it:

- Rust Host to "listening with native session/settings/storage services": exec + dyld ~10–15 ms warm, composition of a profile, mount of native rows. **30–60 ms** [est] if composition does not shell out to Node (the `NodeJsBridgeDiet` already answers known `!!js` expressions natively; keep that list complete so no expression forces a spawn).
- Node on the path at all: 20 ms bare startup [measured here] + worker script parse + your imports. With a userland startup snapshot, **60–100 ms** [est]; with compile cache + bundle only, **300–450 ms** [est].

So the lower bound for a *usable* Host is ~50 ms, and it contains no JavaScript. That is the architecture.

**Web plugin UI: no.** A WKWebView needs a WebContent process (plus Networking and GPU processes on first use), a navigation, and script evaluation. On Apple Silicon that is ~150–250 ms for process + first navigation and whatever your runtime costs on top [est]. If a plugin replaces the composer with DOM, the *plugin's* composer cannot be on screen at 200 ms. What can be true: the native composer is the real input from first frame, and the plugin surface takes over when live (keystrokes already typed are handed over). That is genuine, not a fake frame, but it is a visible swap. Say so in the product.

---

## 3. Q2 — End-state architecture

### Layers and timing (warm targets)

| Phase | When | What | Rule |
|---|---|---|---|
| **L0 Shell** | 0 → ~130 ms | Window, theme tokens, native sidebar frame, native composer focused. Declarative plugin contributions applied (theme, icons, layout, static/animated assets). Host spawned at t≈0, WKWebView warm-up kicked off at t≈0. | No Host, no JS. |
| **L1 Core Host** | spawn+30–60 ms | Rust Host listening; native services only: session index/store, transcript read, settings, storage, auth cookie. Shell fills real session rows and transcript. | No Node spawn. Listener opens here, not after all rows. |
| **L2 Agent plane** | ≤ ~300–500 ms, off the visible path | Native agent loop, LLM, tool registry, approvals. Send becomes live. Typed-and-submitted prompts queue natively until then. | Still no third-party code. |
| **L3 JS plane** | on demand | Node worker spawned at first need: a turn that uses a JS tool/provider, a settings page, a JS command. First-party legacy rows behind activation events. | Idle-exit after N minutes of no use (in-app lifecycle, not a daemon). |
| **L4 Web surfaces** | visible ones from ~250–450 ms | One shared WKWebView for fixed chrome slots; pooled views for scrolling content. Only on-screen surfaces execute. | Client bundles served by the shell, not the Host. |

### Parallel vs serial

- At t=0, in parallel: GPUI init → first frame; `posix_spawn` Host; (if the contribution index says a web surface is visible) create the shared WKWebView.
- Host: native rows mount in dependency order (cheap); listener binds as soon as L1 services exist; L2 continues concurrently behind the open listener. Requests for services not yet mounted wait on that service, not on "boot".
- Shell ↔ Host readiness: replace the 100 ms poll with a blocking read of one "ready" line / wake of the GPUI executor.

### Contribution model (the piece that makes "constant" true)

Copy VS Code's and Raycast's split, three tiers:

- **Tier 0 — declarative** (manifest `contributes`): themes/tokens, icons, fonts, layout and slot ordering, keybindings, command and slash-menu metadata, static images, vector/Lottie/Rive mascots. Rendered natively by GPUI in the first frame. Cost is independent of plugin count. Most "theme + mascot + sidebar restyle" customization belongs here.
- **Tier 1 — native-rendered remote UI**: plugin logic runs in the JS plane and emits a declarative UI tree that GPUI renders (Raycast's model: React reconciler in Node, native rendering). No WebView, no per-surface process, 120 fps by construction. This is the right target for composer extensions, sidebar replacements, cards and tool renderers.
- **Tier 2 — web surface**: arbitrary DOM in WKWebView. Supported, budgeted (see §6), never on the input path.

Each plugin declares **activation events** (`onSurface:<slot>`, `onCommand:`, `onTool:`, `onProvider:`, `onStartupFinished`). Nothing activates without one firing.

### What is cached, and why each is legitimate

| Artifact | Key | Class |
|---|---|---|
| V8 code cache for Host JS | path + content hash | compile artifact |
| Userland startup snapshot of first-party JS (module state before activation) | Node version + bundle hash | compile artifact; contains code and module-level objects, never user data |
| JSC bytecode / HTTP cache for plugin client bundles | URL + content hash | compile artifact (needs a persistent data store for the *code* origin) |
| Contribution index (merged manifests) | per-plugin path + mtime + size + version | derived metadata; optional — scanning 50 manifests warm is single-digit ms |

Never cached: session rows, transcripts, measured surface sizes, rendered frames, plugin-produced state. Sidebar and transcript come from the store on every launch.

---

## 4. Q3 — The 822 ms of serial imports

First, a correction: JS evaluation is single-threaded. `Promise.all(import(...))` overlaps file I/O and resolution only. Compile and top-level evaluation still run one after another. Parallel import is the weakest of your levers.

| Lever | Expected on 822 ms | Notes |
|---|---|---|
| Stop re-importing and re-serializing per row (inspect+activate double RPC, O(n²) loader entries) | −80 to −200 ms [est] | Send loader entries once and deltas after; ship `inject` metadata in the manifest so `inspect_plugin` needs no import. |
| One batched "preload these specifiers" frame at spawn | −50 to −150 ms wall [est] | Overlaps Node work with Rust composition; this is the real "parallel" win. |
| Compile cache (`module.enableCompileCache()` / `NODE_COMPILE_CACHE`) + stable content-hashed worker path | −15–30 % of JS time [est] | V8 already compiles lazily, so the cache mostly saves top-level parse/compile. Do it, do not expect a miracle. |
| Bundle first-party legacy rows into one or a few chunks (shared deps hoisted, pre-resolved) | −30–50 % [est] | Removes per-module resolve/stat/link. Keep per-row entry exports so rows still activate individually. |
| Combined | **~300–450 ms** [est] | Still fails a 200 ms gate. |
| Userland startup snapshot (`node --build-snapshot`, run with `--snapshot-blob`) of the bundled first-party set | **~40–80 ms** [est] | Evaluated module graph is deserialized, not executed. |
| Lazy rows + staged readiness | **0 ms on the critical path** | The only one that satisfies "constant". |

Production-legitimate tricks, with caveats:

- **Startup snapshot**: requires a single-file CJS bundle as the builder entry; module top levels must be side-effect-clean (no open handles, no env/time capture — use `v8.startupSnapshot.addDeserializeCallback` to rebind). Build at package time for the bundled Node. Third-party plugins are excluded unless they opt in via a manifest flag and you build at install time; default them to compile cache.
- **SEA**: packaging only (`useSnapshot`, `useCodeCache`); no speed beyond the two features above. Useful to ship one signed blob.
- **Custom Node build**: worthwhile only for pointer compression (heap −30–40 % [est], 4 GB cap, native addons must be N-API) and `small-icu`. `--v8-lite-mode` and `--jitless` are not acceptable for an agent runtime.
- **Import maps**: Node has none. You already generate a resolution table loaded with `--import`; make sure it uses synchronous `module.registerHooks`, as the Electron shim does. The async `module.register` path starts a hooks thread and costs tens of ms.
- **Alternate runtime (Bun/JSC)**: faster start and lower baseline, real compatibility risk with cordis, MCP SDK and native addons. `DSH_NODE_EXECUTABLE` already lets you run a one-day spike. Do not put it on the plan of record.

Even at L3, startup cost is not the right metric any more; **time-to-first-send** is. Budget: Node worker ready with snapshot in ≤150 ms after first need.

---

## 5. Q4 — Memory

### What your dissection says [measured]

Bare tree 268 MiB = Rust parent 75 + Node worker 193. Full cohort 350 MiB. Live JS heap is only 55 → 69 MiB. The worker's footprint is dominated by a 128 MiB `new_space` that is empty after GC but dirty, plus allocator retention.

### Attacking the 128 MiB `new_space`

That is the young generation at its maximum: startup allocation pressure grew the semi-spaces to their cap, the pages were touched, and V8 does not give dirty young-generation pages back promptly on an idle process.

- **`--max-semi-space-size=4` (try 2, 4, 8)** on the worker command line. `new_space` becomes roughly 2–3× that value: ~8–24 MiB instead of 128. **Expected: −100 to −115 MiB** [est]. Cost: more scavenges and earlier promotion; expect ~5–15 % on allocation-heavy bursts [est], negligible when idle. This is a flag, no custom build.
- Add `--max-old-space-size` as a guard and consider `--optimize-for-size`; measure, do not assume.
- A startup snapshot helps here too: deserialized objects land in old space, so boot never inflates the young generation.
- Bundling and lazy rows reduce the peak that causes the growth in the first place.
- Do not bother with `global.gc()` after boot: your own data shows full GCs did not shrink it.

### Rust parent: 75 MiB, constant

~275 k malloc nodes, ~56 MiB live, no leaks [measured]: this is retained boot structure, most likely `serde_json::Value` trees (compositions, schemas, tool/config catalogs, per-row scopes), the inventory, and embedded script strings (the worker source and Electron shim are `String`-replaced per spawn). Actions: heap-profile once (`MallocStackLogging` + `malloc_history`, or dhat), drop composition/inventory after activation, replace `Value` trees with typed structs or keep them serialized, intern names. **Target 25–35 MiB** [est]. Merging shell and Host into one binary additionally shares text pages.

### Floors (phys_footprint, Host tree)

| Stage | Bare | Full cohort | How |
|---|---:|---:|---|
| Today [measured] | 268 | 350 | — |
| A. Flags only | ~150 | ~215–235 | semi-space cap |
| B. + Rust parent diet + legacy rows lazy (drop the 69 client rows at startup) | ~90–110 | ~120–140 | activation events, heap ~20–30 MiB live |
| C. + snapshot + pointer-compressed Node | ~70–90 | ~95–115 | custom build |
| D. Node not running (no JS plugin needed yet) | **~30–40** | — | L1/L2 native only |

All [est]. Node's own floor is ~15–20 MiB footprint for an empty process, ~45–60 MiB for a lean cordis worker with a handful of rows.

### Against opencode-rune

Their service is 242–278 MiB and their total ~300–430. Stage A alone (one flag) puts the bare Host tree below their service; stage B puts shell + Host at ~135–155 MiB total, less than half their total. This comparison only holds if web surfaces are fixed (§6): the current one-WKWebView-per-surface design adds roughly 40–70 MiB per visible surface [est], plus ~50–70 MiB for the shared GPU and Networking processes, and those are not in your measured tree today because the cohort never rendered plugin UI (the handover notes 82 client packages failed to compose).

Measure with `footprint`/`phys_footprint` per process, summed. Stop using summed RSS; the handover already notes it double-counts.

---

## 6. Q5 — Plugin UI rendering path

**Cost per surface today** [code + est]: a new `WKWebView` with a new configuration generally gets its own WebContent process; each loads the full runtime page from the Host and boots the plugin client runtime again. Roughly 150–300 ms and 40–70 MiB each. With "all 131 slots modified" and even 8–12 visible, that is ~0.5 GiB and a second or more of staggered pop-in. This design has a hard ceiling of about 2–3 visible surfaces inside your memory target.

**Options**

| Option | Verdict |
|---|---|
| One WKWebView per surface (current) | Keep only as a fallback for heavyweight isolated surfaces. |
| **Single shared WebView, many surfaces** (transparent, window-sized; GPUI sends slot rects; each surface is a positioned DOM root in one runtime) | **Primary path for fixed slots**: sidebar, header, composer adornments, overlays, mascots. One process, one runtime boot, ~60–90 MiB total for all of them. You already have the cut-out masks and hit-box plumbing. |
| Views sharing one WebContent process (`_relatedWebView`, private API) | Acceptable for you (not on the Mac App Store, locally signed) but fragile across macOS releases. Use for **scrolling** surfaces, where an NSView frame moves in the same CATransaction as the GPUI frame and therefore stays glued; DOM-positioned surfaces in a shared view lag native scroll by 1–2 frames. Pool 2–4 views, recycle as rows leave the viewport. |
| Texture sharing (render web to IOSurface, draw in GPUI) | **Not available.** WKWebView has no offscreen compositor output; `takeSnapshot` is far too slow for 60 fps. CEF off-screen rendering can do it and costs 150 MiB+ and a Chromium dependency. Reject. |
| Tier 1 native-rendered UI trees | The real answer for most slots; no surface cost at all. |

**Required changes regardless of option**

- Serve the runtime page and plugin client bundles from a `WKURLSchemeHandler` in the shell (mmap from disk). Plugin UI then no longer waits for the Host, and you can start the WebView at t≈0.
- Use a persistent data store for the code origin so WebKit can keep bytecode and resource caches. Keep cookies/session state non-persistent. Verify the bytecode-cache benefit by measurement; I have not confirmed it for custom schemes.
- Create the shared WebView at launch only when the contribution index says a Tier 2 surface is visible; otherwise on first need. Drop the fixed 1200 ms delay.
- Replace `evaluateJavaScript` measure polling with `WKScriptMessageHandler` pushes driven by `ResizeObserver`. Do not call `request_animation_frame` in a loop while a surface is mounting; wake on the event.
- Split the client runtime: a small kernel (slot registry, bridge) and per-plugin chunks loaded when their slot becomes visible.
- Only update mask layers when occlusion rects change; per-frame `CAShapeLayer` rebuilds are a 120 fps risk.

**How many visible surfaces at startup?** With the shared view: effectively bounded by plugin JS cost, not by surfaces — budget ~250–450 ms warm to first plugin pixel and ~5–20 ms per additional light surface [est]. With per-surface views: two, at most three.

---

## 7. Q6 — What you are missing

- **Staged readiness** (VS Code's lifecycle phases: Starting → Ready → Restored → Eventually). You have one phase. This is the largest single omission.
- **Activation events + manifest contributions** (VS Code) — the mechanism behind "constant regardless of installed count".
- **Reconciler-to-native plugin UI** (Raycast) — avoids WebViews for the common cases.
- **Declarative themes and WASM extensions** (Zed) — Zed loads no extension code to paint; consider WASM (wasmtime) for hot-path plugin logic later, not now.
- **Single binary, multi-call** — shared text pages, one cold page-in, one signature.
- **In-process read-only store access** from the shell would beat any IPC, but your `shell.live` gate requires Host-reconciled rows, so prefer a fast L1 Host and keep the gate honest.
- **Order files, lazy framework loading, `F_RDADVISE`** for cold start — standard in Chrome/Safari, absent here.
- **Signposts** (`os_signpost`) across shell, Host and worker with one shared epoch, so a launch is one Instruments trace instead of three JSONL files. The current `mark()` reopens and appends a file per event with ms resolution; fine for gates, too coarse for a 130 ms budget.
- **Benchmark invariants as tests**: "Node pid does not exist at `input.ready`", "zero plugin module evaluated before `content.live`", "marks at 0 plugins ≈ marks at 50 plugins within noise", "WebContent process count ≤ N".
- **Idle teardown**: Node worker and pooled WebViews released after inactivity, re-created on demand. This is lifecycle inside the app, not a daemon.
- **The competitor's numbers are daemon-assisted.** Your honest comparison is their cold-with-service-start, not their attach time.

---

## 8. Q7 — Ordered execution plan

Warm numbers; `input` = `input.ready`, `shell` = `shell.live`, `content` = `content.live`. All impacts [est] against the frozen baseline (input 1750, content ~1990, cold input 3000).

| # | Step | Expected result | Effort |
|---|---|---|---|
| 1 | **Pre-Host composer**: construct the main view and composer in the first frame; replace the 100 ms poll with an event; queue submits until L2. | input 1750 → **~160–170**; cold 3000 → ~770 | days |
| 2 | **Worker flags**: `--max-semi-space-size=4`; stable hashed worker script path; enable compile cache. | Host tree −100–115 MiB; boot −100–200 ms | 1–2 days |
| 3 | **Staged Host readiness**: bind the listener after native session/settings/storage rows; router accepts late services. | shell/content ~2000–2200 → **~230–300** (if those services are fully native; if any still routes through a legacy row, port that row first — `dsh-api-session-controller` is on the legacy list) | 1–2 weeks |
| 4 | **No Node before `content.live`**: move legacy rows behind activation events; remove the 69 `dsh-client-*` rows from native-shell startup; complete the native `!!js` expression table. | critical-path JS 822 → 0; bare Host tree → ~35–45 MiB until first JS need | 2–3 weeks |
| 5 | **Fix the bridge protocol**: loader entries once + deltas; `inject` from manifest; batched preload frame. | time-to-first-send −150–300 ms | 1 week |
| 6 | **Bundle + startup snapshot** for first-party JS. | Node worker ready ≤100–150 ms after first need | 1–2 weeks |
| 7 | **Web surfaces v2**: shell-served scheme handler, one shared WebView for fixed slots, pooled related views for scrolling slots, push-based measurement, split runtime. | first plugin pixel ~250–450 ms warm; memory flat in surface count (~60–90 MiB total) | 3–4 weeks |
| 8 | **Contribution model**: manifest `contributes` (Tier 0) + activation events; then Tier 1 UI trees. | themes/mascots/layout in first frame, constant in plugin count | 3–6 weeks, incremental |
| 9 | **Rust parent diet**: profile, drop boot structures, typed data. | 75 → 25–35 MiB | 1 week |
| 10 | **Cold start**: single multi-call binary, order file, lazy framework loading, read-ahead. | cold process.start 220 → ~120–160; cold input → **~350–450** | 1–2 weeks |
| 11 | **First-frame trim**: signposts, defer runtime/fonts/claims. | warm first frame 160 → ~110–130 | 1 week |
| 12 | Optional: pointer-compressed Node, Bun spike. | heap −30–40 % | spike first |

Steps 1 and 2 are independent and should land this week. Step 3 is the real architectural change; 4 depends on it. Step 7 can run in parallel with 3–6 because the scheme handler removes its dependency on the Host.

### What will not work — do not spend time on it

- **Parallel `import()` as a headline fix**: I/O overlap only; expect 10–20 %.
- **Compile cache as a headline fix**: 15–30 % of JS time.
- **Any plan that keeps Node on the path and expects 200 ms**: the floor with every trick is ~60–100 ms for Node alone, on top of Host and first frame, and it grows with plugin count.
- **Texture-sharing WKWebView into GPUI**: no public API.
- **One WKWebView per slot at scale**: ~50 MiB and ~200 ms each.
- **A 200 ms purge-cold gate**: the kernel and dyld spend more than that before your code runs.
- **Web-rendered composer visible at 200 ms**: process launch alone exceeds the budget.

### Gates I would adopt

| Mark | Warm p90 | Cold (purge) p90 |
|---|---:|---:|
| `input.ready` (native composer focused) | 200 ms | 450 ms |
| `shell.live` / `content.live` (real rows) | 300 ms | 650 ms |
| First Tier 2 plugin pixel | 500 ms | 1000 ms |
| Send live (L2) | 600 ms | 1200 ms |
| Host tree, no JS plugin live | 45 MiB | — |
| Host tree, JS plane live | 120 MiB | — |
| Shell + Host + all WebKit processes, heavy customization | 300 MiB | — |
| Marks at 50 plugins vs 0 plugins | within run-to-run noise | same |

## 9. Open items to verify before committing to numbers

1. Signpost the warm 7 → 160 ms window; I have not seen its breakdown.
2. Confirm which L1 services (session list, transcript read) are native today versus legacy; this decides whether step 3 is one week or three.
3. Measure semi-space values 2/4/8 against boot time and a streaming turn.
4. Measure a real rendered plugin cohort (the current one did not compose its client packages), including WebContent/GPU/Networking footprints.
5. Prototype `_relatedWebView` process sharing and the scheme-handler load on your minimum macOS version.
6. Split the 822 ms into import/evaluate versus bridge round-trip and scope serialization.
