# DSH native — memo v2: turning the two "impossible" verdicts into "possible IF / WHEN / BY"

Follow-up to `DSH-STARTUP-ARCHITECTURE-VERDICT.md`. Still read/analyze only for the repo. This time I ran spikes on the Devin VM (macOS 26.6.2, virtual M4 Pro, 16 GB); sources are attached.

Labels: **[spike]** = measured here, **[measured]** = your handover numbers, **[est]** = estimate, **[unverified]** = needs the named spike before anyone builds on it.

Limits of the spikes, stated once: this is a VM with paravirtual graphics and storage. One to three samples per condition. Ratios and orderings are reliable; absolute numbers for window first draw and WebKit process start are probably pessimistic and must be re-measured on a physical Mac.

---

## 0. Revised verdicts

| v1 "impossible" | v2 verdict | Becomes possible… |
|---|---|---|
| Purge-cold typing in 0.1–0.2 s | **Still impossible, for every app, and I now have proof it is not your binary.** But purge-cold is a lab artifact that a real user does not hit. | …**IF** "cold" is redefined as *first launch after reboot/login* (system frameworks warm, app binary cold). Then typing ≈ warm + 15–60 ms, i.e. **~170–230 ms** on this VM. |
| Web-rendered plugin UI in 0.1–0.2 s | **Still impossible, and worse than I estimated on this VM** (first WKWebView ≈ 1.0–1.1 s to first script). | …**BY** not using the web for it. Plugin UI expressed as trees and evaluated by an in-process JavaScriptCore context costs **~10–15 ms for 40 plugins / 120 slot trees** and can land in the first or second frame. |

The second row is the important one. It replaces "Node worker + WKWebView" (two process launches, ~0.3–1.4 s) with "system JS engine inside the shell" (no process launch) for the UI part of plugins.

---

## 1. Purge-cold: what the measurements say

### 1.1 Spike results [spike]

A 70 KB Swift/AppKit binary that opens one window and draws one string (`win`), a 17 KB C `main(){return 0}` (`hello`), and `node -e 0` (68 MB `libnode`):

| Condition | pre-`main` | `main` → first draw | Notes |
|---|---:|---:|---|
| `win`, warm | 4–10 ms | 150–180 ms | DSH warm first frame is 157–166 ms [measured] |
| `win`, right after `sudo purge` | 190–440 ms | 800–1390 ms | DSH purge-cold: process.start 217–224, first frame 761–786 [measured] |
| `win`, purge + 20 s idle | 13–21 ms | ~755 ms | system re-paged dyld cache on its own; AppKit/CoreText/WindowServer paths still cold |
| `win`, purge → launch a *different* AppKit app → `win` | 6–8 ms | **151–180 ms** | equal to warm |
| `hello`, purge / warm | 4.9 / 3 ms wall | — | libSystem never really leaves memory |
| `node -e 0`, warm | 31–34 ms wall | — | |
| `node -e 0`, purge → AppKit app → node | 139–256 ms wall | — | **app binary cold, system warm: +110–220 ms for a 68 MB library** |
| `node -e 0`, right after purge | 435 ms wall | — | |

### 1.2 What this proves

1. **Purge-cold is the cost of the operating system's own frameworks, not of your app.** A 70 KB binary has the same pre-`main` (190–440 ms) and the same or worse first draw (800–1390 ms) as DSH (217–224 / 761–786 ms). DSH adds roughly nothing on top of an empty AppKit app in that state. No binary-size work, order file, or multi-call binary can move it, because the pages being faulted are in the dyld shared cache (AppKit, CoreText, CoreAnimation, Metal, fonts) and in WindowServer paths.
2. **Purge-cold is not a user condition.** `purge` evicts the shared-cache pages that Dock, Finder, loginwindow and every menu-bar item keep hot for the entire login session. As soon as *any* AppKit app has run after a purge, a second app launches at warm speed (row 4). After a reboot the user's desktop itself is that "other app". The state "AppKit is not in memory but the user is clicking your Dock icon" does not exist outside a benchmark.
3. **The real cold cost is your own binary's page-in**, and it is proportional to pages touched, not to file size. Node touching part of a 68 MB library cold costs +110–220 ms. That is the term you control.
4. **Warm first draw of an empty AppKit window is 150–180 ms on this VM** — DSH is already at that floor. My v1 "trim first frame to 110–130 ms" is therefore [unverified] on this machine class; on physical hardware the same empty window should be much faster, and that number, not the VM's, is the floor to gate against.

### 1.3 What macOS actually retains across launches

- **File pages of your binary stay in the unified buffer cache after quit**, as inactive pages, until memory pressure reclaims them. There is no timer. A daily user on a machine that is not thrashing gets warm launches all day. [standard Darwin VM behaviour; quantify with spike S2]
- **dyld launch closures / prebuilt loader sets** are built once per binary version and cached on disk by the OS. Automatic.
- **Code-signature and Gatekeeper/XProtect assessment** are paid on first launch after install or update: hundreds of ms to seconds, once. Unavoidable, not a steady-state number; exclude from gates but report it.
- **No app-specific prefetcher.** macOS has nothing like Windows Prefetch/SuperFetch that pre-reads your app before the user asks. [my understanding; unverified]
- **launchd socket activation does not help.** It holds a socket with no process, true, but the process it starts on demand is exactly as cold as the one the Dock starts. Nothing is kept warm by a socket. It also requires a registered LaunchAgent, which is the thing you ruled out in spirit.

So for a user, exactly three cold states exist:

| State | Frequency | What is cold | Expected typing time |
|---|---|---|---|
| First launch after install/update | once per version | signature assessment, closure build, binary | 0.5–2 s, one time [est] |
| First launch after reboot/login | ~daily to weekly | **your binary only** | warm + own page-in |
| Launch after heavy memory pressure | occasional | part of your binary | between warm and the row above |

### 1.4 Making "first launch after reboot" hit ~200 ms

The budget is: warm first frame + cold page-in of the pages DSH touches before first frame. Minimizing the second term:

| Mechanism | Effect | Notes |
|---|---|---|
| **Order file** (`-order_file`, generated from a startup trace) | scattered faults → one contiguous range | The biggest single lever: random 16 KB faults cost ~0.1–0.3 ms each; a contiguous range is read in large clusters. |
| **Read-ahead as the first instruction** (`fcntl(F_RDADVISE)` / `madvise(MADV_WILLNEED)` on the startup range, on a helper thread) | overlaps I/O with dyld and AppKit init | Only useful after the order file makes the range small and contiguous. |
| **Keep Node and WebKit out of the path** | −110–220 ms (Node, measured above) and more for WebKit | Already the v1 plan; this spike is the number behind it. |
| **Lazy-load rarely used frameworks** (`dlopen` on first use) | fewer cold non-shared-cache pages, fewer initializers | WebKit itself lives in the shared cache but its initializers and XPC services do not come free. |
| Smaller text: `panic=abort`, fat LTO, `opt-level="s"` on cold crates, full symbol strip | fewer pages overall | Current release profile strips debuginfo only. Secondary to ordering. |
| Single multi-call binary (shell + Host) | Host spawn re-uses pages the shell just read | Removes a second cold binary. |
| Compressed segments | **No.** | Not supported for signed Mach-O text; pages are validated against the signature as they fault in. |

Expected: startup-touched text+data of ~10–25 MB [est], read contiguously at SSD speed and hashed, costs **~15–60 ms** [est]. That gives:

> **Post-reboot cold `input.ready` ≈ warm + 15–60 ms.** On this VM that is ~175–230 ms; on hardware, wherever warm lands plus the same increment.

**An optional step past that, which you must judge against your "no cheating" rule:** a one-shot login item that reads the startup range of the binary into the page cache and exits within milliseconds. Resident memory afterwards is zero and no process exists, so it is not a daemon. It is, however, prewarming, and it only survives until memory pressure. I would not ship it: the gain is ≤60 ms on one launch per reboot.

### 1.5 The honest gate

- Keep purge as a **stress** number, and report DSH **relative to the empty-AppKit-window control measured in the same run**. "DSH purge-cold = control + X ms" is a meaningful, improvable number. "DSH purge-cold < 200 ms" is not achievable by any windowed app on this OS.
- Add the gate that matches reality: **reboot → login → wait for idle → first launch**.
- Check how opencode-rune's 557 ms "cold" was produced. If its service was already running, or the purge was followed by any other GUI launch, it was not measured in the state DSH was.

### 1.6 Verification spikes (cold)

| ID | Spike | Proves |
|---|---|---|
| S1 | Run `win` control + DSH in the same purge cycle on a physical Mac, 10× | DSH's own purge-cold increment over the OS floor |
| S2 | Reboot → idle 60 s → launch DSH; repeat after 1 h / 8 h of normal use and after a memory-pressure tool | what "cold" really is for a daily user, and how long pages survive |
| S3 | Count pre-first-frame page faults and bytes (`fs_usage -f diskio`, `vmmap`, Instruments File Activity) | size of the startup range; whether 10–25 MB is right |
| S4 | Build with an order file + read-ahead, re-run S2 | the 15–60 ms claim |
| S5 | Empty GPUI window (no DSH code) warm on hardware | the true warm first-frame floor |

---

## 2. Web-rendered plugin UI at 0.1–0.2 s

### 2.1 Spike results [spike]

One window; first `WKWebView` created either before or right after the native first draw; trivial HTML that posts a message on script start and after two animation frames; then a second and third view. Non-persistent data store, as in your code.

| Measurement | Result |
|---|---|
| First view: creation → first script executes | **~950–1100 ms**, warm, in all 11 runs |
| Same after purge | ~1700 ms |
| First view created *before* the window (t≈60–110 ms) instead of after first draw | no earlier plugin pixel; **native first draw delayed by 50–100 ms** |
| `WKWebView` constructor + `load` on the main thread, first view | 27–107 ms warm, 277 ms after purge, 540 ms on first-ever launch |
| Private `-[WKProcessPool _warmInitialProcess]` called at t≈60 ms | first script ~30–50 ms earlier; constructor drops to ~2–30 ms |
| Page from `WKURLSchemeHandler` instead of `loadHTMLString` | same timing; handler is called ~45 ms before script runs |
| **Second and third views in the same app**: creation → 2nd animation frame | **35–85 ms** |
| Processes after 3 trivial views | 3 × WebContent at **11–12 MiB each**, GPU 10 MiB, Networking 5 MiB |

Reading it:

- **The cost is the first WebKit bring-up in the app, not "a WebView".** After it, WebKit keeps a spare prewarmed WebContent process *inside your app's process tree*, and additional views cost tens of ms. That prewarming is per app. There is no system-wide WebContent process you can adopt, and nothing survives your app's exit.
- **Sampling the first WebContent process shows ~80 ms of CPU inside a ~1 s wait.** So most of the second is waiting (XPC service launch, sandbox setup, GPU/Networking process bring-up), which is the part most likely to be inflated by virtualization. **I do not know the physical-hardware number**; my v1 estimate of 150–250 ms is [unverified] and this spike is the first thing to re-run on a real Mac.
- **Starting the WebView at t=0 "in parallel" does not work as hoped.** Construction must happen on the main thread and blocks it; done before first frame it pushes typing out by 50–100 ms and gains nothing. The right moment is immediately after the first frame is committed, with the private prewarm call (if you accept private API) issued earlier.
- **Correction to v1:** I said ~40–70 MiB per surface. The process baseline is ~11 MiB; the rest is whatever the page loads. Since each of your surfaces loads the full plugin runtime page, the per-surface total still depends on that runtime's heap, but the floor per extra view is lower than I stated. One process per view remains the default (3 views → 3 WebContent processes).

### 2.2 Can the web path converge to imperceptible?

Best case sequence, warm: first frame at T₀ (~160 ms here) → create shared view (~30 ms main-thread stall, keystrokes are queued by the OS, not lost) → WebKit bring-up W → runtime kernel + visible plugin chunks R.

- This VM: W ≈ 1000 ms → first plugin pixel at **~1.2–1.4 s**.
- If hardware W is 150–250 ms [unverified] and R is held to 50–100 ms: **~400–550 ms**.

Neither is 0.2 s. A suspended WebContent process kept between launches would be resident memory and is not something WebKit exposes anyway. So for DOM surfaces the statement is:

> Web plugin pixels become **non-disruptive** (not instant) IF the slot's geometry is reserved natively from the first frame, the surface fades in when ready, and it never owns input focus at launch. They do not become instant by any legitimate mechanism.

### 2.3 The mechanism that does make it possible: in-process JavaScriptCore + native trees

[spike] `JavaScriptCore.framework` is a system framework in the dyld shared cache (no binary size, already hot because the system uses it). In a bare process:

| Step | Time |
|---|---:|
| Create `JSContext` | **2.3–2.4 ms** |
| Evaluate 233 KB of synthetic plugin code: 40 plugins, 2,400 functions, building 120 slot trees (a 50-row sidebar list, a composer add-on and an overlay per plugin) | **7.3–7.6 ms** |
| Parse the resulting 249 KB tree on the native side | 3.1 ms |
| Total | **~13.6 ms** |
| Whole-process footprint afterwards | 9 MiB |

That is two orders of magnitude cheaper than either a Node worker (20–30 ms bare, plus your bridge and imports) or a WebKit bring-up, and it involves **no process launch**. Run it on a background thread started at t≈0 and the trees are ready before GPUI has finished building its own first frame.

So the architecture for plugin UI becomes three tiers with very different costs:

| Tier | What | Where it runs | Ready at (warm) | Scales with |
|---|---|---|---|---|
| 0 | Manifest contributions: tokens/themes, icons, fonts, layout order, static and vector/Lottie/Rive/sprite assets, command metadata | Rust, from manifests | **first frame** | nothing (index of manifests) |
| 1a | Declarative templates with bindings to native state (session list, model, counts) | Rust | **first frame** | nothing |
| 1b | Plugin *view code* → UI tree | **in-process JSC**, UI-plugin isolate | **first or second frame** (+10–30 ms) | visible slots only |
| 2 | Arbitrary DOM | shared WKWebView | +W+R after first frame | per visible web surface |

Design rules for Tier 1b:

- A plugin's **UI entry** is a separate, small, side-effect-free bundle (no Node APIs, no network at module top level). The backend entry (tools, providers, MCP) stays in the Node plane and stays lazy. This is VS Code's "UI extension vs workspace extension" split.
- Evaluate **only the entries whose slots are in the first frame**; everything else on first reveal. That keeps the cost proportional to what is on screen, not to what is installed. With 40 plugins all visible it is still ~10 ms.
- Trees are produced **every launch from current code and current state**. Nothing rendered is cached, so the no-stale-frame rule holds. The legitimate cache is JSC bytecode for the bundles, keyed by content hash [unverified: the public JSC API does not expose a bytecode cache; with 7 ms total there may be no need].
- Events (click, input change) go from GPUI to the isolate as messages; the isolate returns a new tree or a patch. A React-style reconciler in the isolate is optional; plain functions suffice.
- JIT is unnecessary for this workload. Under hardened runtime in-process JIT needs the `allow-jit` entitlement; without it JSC falls back to its interpreter. The spike numbers were taken in an unsigned CLI process; re-measure in the signed app [unverified].
- Isolation: one `JSVirtualMachine` per trust domain if you need it; a context costs ~2 ms and a few hundred KB.
- Budget a hard time limit per plugin UI entry (e.g. 5 ms) with a native placeholder of the slot's reserved size if exceeded; report offenders in the plugin manager. This is what keeps "constant" enforceable against bad plugins.

**With this, the user's sentence becomes true as written for native-renderable customization:** a custom composer, restyled sidebar, mascots and theme, from 50 plugins, all genuinely rendered in the first frame, with no dependence on Node, the Host, or WebKit.

### 2.4 How much real customization is native-renderable?

I extracted 43 of the slot identifiers present in this branch (the rest of the ~131 follow the same families) and classified them by what they hold:

| Family (examples from the branch) | Share of slots [est] | Tier |
|---|---:|---|
| Actions, icons, labels, indicators, tabs (`sidebar.session.action`, `sidebar.session.row.leading`, `conversation.input.model.label`, `settings.section.icon`, `sidebar.right.pane.tab.title`, `conversation.session.header.utilities`) | ~55–60 % | 0 / 1a |
| Region containers and replacements (`shell.sidebar`, `shell.header`, `shell.bottom`, `conversation.composer`, `conversation.composer.dock`, `sidebar.panellist`, `conversation.hero.agentPreset`) | ~20–25 % | 1b |
| Overlays and ambient elements (`shell.overlay`: mascots, avatars) | ~3–5 % | 0 if sprite/Lottie/Rive; 2 only for WebGL/Live2D-class rigs |
| Rich content renderers (`conversation.chat.markdown.fence`, `conversation.chat.node`, `spec.inline.block`, `sidebar.right.tab.document.unpreviewable`) | ~10–15 % | split: code/tables/cards native; charts, Mermaid, HTML artifacts, embeds need DOM |

So **~85–90 % of slots by count, and ~95 % or more of what is on screen at launch**, can be Tier 0/1 [est]. What genuinely needs DOM is content inside the transcript or a side pane (diagrams, charts, HTML/iframe previews, third-party embeds) and exotic mascots. Those appear after the user has started reading or scrolling, where a 300–500 ms fade-in is not a launch-time event.

Two caveats that decide whether this is real:

1. **That percentage describes what plugins could be, not what they are.** Today's client plugins are React/DOM packages (69 `dsh-client-*` rows on the legacy list). Their native-renderable share is 0 % until they target a tree API. The migration path with the least friction is a constrained component kit plus a React reconciler that emits trees, so plugins written against the kit run unchanged in the isolate, and plugins that reach for raw DOM/CSS stay Tier 2. Expect arbitrary CSS to be the dividing line.
2. **The component vocabulary is the product.** If it lacks something popular (custom-drawn canvas, CSS animation, rich text editing inside a plugin composer), authors fall back to Tier 2 and the launch promise erodes. Budget real design time for: stack/grid layout, text with spans, image/vector/animation, list with virtualization, button/menu/popover, text input with completions, and a `canvas`-like primitive with a display-list API.

Does the "impossible" then matter for perceived experience? **No, provided two rules are enforced:** no Tier 2 surface may own launch focus (the composer's text input is always native; a web composer add-on decorates it), and every Tier 2 slot has natively reserved geometry. Under those rules the only thing a user can perceive is a diagram or embed fading in around 0.4–0.5 s on hardware, below the fold.

### 2.5 Verification spikes (plugin UI)

| ID | Spike | Proves |
|---|---|---|
| W1 | Re-run `wk` on a physical Mac, signed, inside an `.app` bundle, 10× | the real W (150–250 ms or ~1 s) |
| W2 | Same with `_warmInitialProcess` issued before first frame and the view created right after it | best achievable first web pixel |
| W3 | Shared view + your real runtime kernel + 5 real plugin chunks | R, and the memory of the shared-view design |
| J1 | Port 3 real client plugins' view code (one sidebar action set, one composer add-on, one sidebar replacement) to a tree API; evaluate in JSC inside the signed shell | Tier 1b time and footprint with real code, JIT off |
| J2 | Render those trees in GPUI in the first frame; diff `input.ready` and first-frame time against no plugins | the "constant regardless of customization" claim |
| J3 | 50 synthetic UI entries with a 5 ms budget and one deliberately slow plugin | enforcement works; startup marks unchanged |
| A1 | Classify all ~131 slots and the top 30 marketplace plugins by tier | the 85–95 % estimate |

---

## 3. Summary in the requested form

**Cold start**

- Typing in ≤0.2 s after `sudo purge` is impossible **for any windowed macOS app** — an empty 70 KB AppKit binary takes 0.8–1.4 s there.
- It becomes possible **IF** cold means first launch after reboot, **BY** making the startup-touched part of the binary small and contiguous (order file, read-ahead, single binary, no Node/WebKit before first frame): **warm + 15–60 ms** [est], proven by spikes S2–S4.
- It is true **WHEN** the user launches the app at any other time of day without memory pressure, because the OS keeps the pages.

**Plugin UI**

- DOM in 0.1–0.2 s is impossible: first WebKit bring-up is 1.0–1.1 s on this VM and at best a few hundred ms on hardware.
- Customized UI in the first frame becomes possible **BY** expressing plugin UI as manifest contributions and UI trees evaluated in an in-process JavaScriptCore context (~14 ms for 40 plugins / 120 slots, no process launch), **IF** plugins target a tree/component API rather than raw DOM.
- The remaining DOM cases stop mattering **WHEN** they are barred from launch focus, given reserved geometry, and served from one shared view created right after the first frame.

## 4. Changes to the v1 execution plan

| Change | Why |
|---|---|
| Insert **"Tier 1b isolate: in-process JSC + tree renderer"** directly after the pre-Host composer (v1 step 1), ahead of web surfaces v2. Spikes J1–J2 first, ~1 week. | It is the only mechanism that satisfies "all visible customization almost instantly", and it is independent of Host and Node work. |
| Demote **web surfaces v2** (v1 step 7) to "content and compatibility path". Keep the shared view and scheme handler; drop the goal of fast first web pixel. | W is outside your control. |
| Replace the **purge-cold gate** with "control + X ms" plus a **post-reboot gate** of warm + 60 ms. | Section 1.2. |
| Mark v1's **first-frame trim to 110–130 ms** as unverified until S5. | The empty-window floor on this VM equals your current number. |
| Run **W1 and S1 on physical hardware before anything else** — one day. | Both of this memo's largest uncertainties are VM artifacts or not; everything downstream depends on which. |

## 5. Attached spike sources

`spike-sources.tgz`: `hello.c`, `win.swift` (window first draw + pre-main), `wk.swift` (WKWebView timing; args `early`, `late`, `prewarm`, `scheme`, `fp`), `jsc.swift` (in-process JavaScriptCore tree evaluation). Build with `swiftc -O`.
