# DSH Native: fleet status

**As of 2026-12-08.** Evidence-backed. "Verified" means checked in the packaged
app (DSH.app from `build-dsh-app.sh`, or the same app with a rebuilt
`dsh-native` swapped in), unless a row says otherwise. Numbers come from the
VM unless marked otherwise.

## Oracle references available

| Reference | How | Limits |
|---|---|---|
| Oracle Web client | `node --import tsx/esm apps/cli/src/bin.ts web` with the same home | Runs the web profile, not desktop |
| Oracle desktop Host | `~/dsh-test/oracle_desktop_host.mjs`: forks `apps/desktop-host` with `--expose-internals` and the one `desktop-auth` IPC message Electron sends | Backend only. Its two telemetry rows need Electron's app version |
| Oracle Electron window | Not available | Electron binary not installed; download deferred by the owner |

## Verified since the 2026-12-08 09:45 board

| Item | Verdict | Evidence |
|---|---|---|
| Full Web client mode (plugins that rewrite the shell) | PASS | db230b23f, 2dfa2265d; FULL-CLIENT-MODE.md |
| claude-style home screen | PASS (visual) | #d97757 ±18: 1006–1150 px native vs 1107 oracle, at the same 1440×900 capture |
| codex-ui, liang-skin | Render in full mode | FULL-CLIENT-MODE.md; interaction rows still owed |
| Traffic lights at {16,18}; `data-platform` and `data-fullscreen` markers | PASS | 1a3aa67d3, 4486b56eb; enter and exit fullscreen captured |
| Load classifier v1 (data only) | PASS | 4e7b9de26; PLUGIN-LOAD-MODE.md |
| session-checkpoint-policy mounts natively | PASS (mount) | 0ec438f5d |
| checkpoint flush awaits durable SessionPersistenceRuntime flush | PASS (mount + unit 12/12 + packaged behaviour): killed packaged bash turns mid-dispatch on the native-cs and native-stock copies; the pre-kill plaintext survived exactly once and resume appended only interrupted tool/step/turn records | b347d4a36; CHECKPOINT-BEHAVIOUR-PROOF.md |
| ctx.sessionPersistence worker projection (create/open/flush/stat/list + handle ops), owner installed before rows boot | PASS (mount: workspace, schedule, message-feedback; JSONL round-trip test) | this change |
| ctx.authorization.registerFlow projection (worker runner, native AuthorizationService; session commit/notify/prompt proxied; cancel aborts the runner) + pre-boot credentials/* owner | PASS (mount: deepseek-account). Flow run not yet exercised end to end in the packaged app | this change |
| Call-time surface of newly mounting rows: authorization.begin (sign-in; interaction notify/prompt via worker functions, signal aborts), credentials.modifyRecord (worker mutator under the store lock), sessions.flush (store notify + awaited persistence flush) | PASS (compile + unit; no failures in packaged probe). Not yet driven through a real sign-in | this change |
| compaction-image-offload native factory, stage 1 (image/offload message projection) | PASS (mount, native; admission tests 9/9) | earlier |
| compaction-image-offload stage 2: native agent/request-error and compaction/summary-error recovery (row provides `compactionImageOffload`; composer listener downstream of retry; summary error carries offloadImages; compaction facade re-syncs and derives through live projections) | PASS in integration (`session-controller/tests/image_offload_native.rs` 3/3: retry with no llm/retry, unmounted/deactivated rows inert, re-summarize after offload). NOT live on desktop, see next row | a28dd4bda |
| Desktop turn composer is built without the booted profile: `install_desktop_remote_with` opens `BrowserBackend` with `profile = None`, so desktop turns get only the native retry listener (packaged trace: `request_error dispatch listeners=1 registered=1`) and no compaction, presets, JS pre-step bridge, workspace changes, goal rounds or image offload. Desktop sessions also use a fresh `SessionStore::new()` without the profile message projections, so an `image/offload` append is rejected there | OPEN, predates goal 4; scope decision for the user (wire desktop turns to the profile services) | - |
| Worker dispatch of agent/request-error | BLOCKED: bundled `dsh-llm-retry` runs as a legacy worker module with its own `agent/request-error` listener, so dispatching to the worker would double retries behind the native retry listener. WIP patch on the VM (`~/dsh-test/goal4-worker-dispatch-wip.patch`); needs llm-retry kept out of the worker or given a native owner first | - |
| Composer input in the packaged app (P0, blocks every packaged turn check). Control: the same cliclick sequence types colon text and Cmd+V pastes correctly in TextEdit, so it is an app bug. Observed: a typed prompt arrives scrambled/truncated ('...its output.' -> 'uotput.'), Cmd+V inserts nothing. Lead: the app installs no menu bar (no set_menus), so no Edit menu sends paste:/selectAll: to the WKWebView; typing reorder still undiagnosed | OPEN | - |
| Worker session handles released on plugin dispose (owned by the opening activation, swept after the row's own disposers) | PASS packaged (`tools/vm-harness/g5_probe.sh`: row left a write handle open; on live removal its own teardown still flushed it (`teardown flush ok`), then the re-added row reopened the writer) and unit. Handles opened outside an activation context (no owning row) are released only on worker exit | 3edbf4986, follow-up |
| Worker authorization flows withdrawn on plugin dispose | PASS packaged (same probe: after remove/re-add, the worker-exit count was 2 = 1 bundled flow (baseline kill without the probe logs flows=1) + the re-added probe flow, so the first probe flow had been withdrawn) | follow-up |
| Client-half deferral in the slim plugin runtime (inert never; halves whose every slot is `settings.section` on the settings page's first section read; other deferred halves 1.5 s after the runtime paints; held rows closed over inject/external; `DSH_CLIENT_DEFER=off`) | PASS packaged (`tools/vm-harness/g7_probe.sh`, six fixtures: eager halves at boot ~1.21 s, tab and plugins-page halves at idle 2.78 s, settings half on settings open 9.15 s, inert half never; each applied once; off-switch applies all six at boot). Static verdict only, not trace-confirmed; full and browser clients still eager; external closure unproven. Inert proof never fires on registration-form bundles | 9ed89cd71, follow-up |
| False-lazy audit of v6 classifier + v7 fix (223 re-cloned, stratified seed 8; TS-parser auditor + hand adjudication + 20 blind reads; new `uncovered-surface` host and `theme-override` client evidence, schema 5) | MEASURED (lower bounds; hand-pass recall ~70%): v6 strict false-lazy >=16.1% weighted (pre-registered), visible >=9.9%; lazy_candidate >=31/70 strict, >=27/70 visible; host_inert 0/80; deferred >=18/68 strict, >=2/68 visible. v7 catches 19/19 independently found visible lazy falses + 2/2 deferred, in-sample only. No packaged v7 proof, no v7 rescan. See PLUGIN-LOAD-MODE.md | 3ae745942, follow-up |
| Market plugin compatibility sweep (goal 9: 115 valid of 134 sampled, seed 9, sandboxed pnpm install, oracle host vs packaged app, observer-dumped loader states) | MEASURED: 110/115 = 95.7% compatible (95% CI 90.1–98.6%), weighted 96.5%; 76/79 = 96.2% where the oracle activates everything. 5 mismatches, none loader-caused: module resolution ×2 (ctxfold, helloworld), silent drop (fork-tree), disabled/preset (ultracode), inject leniency (auto-update). Client halves and tool execution not compared. Fixes pending | this commit |
| Worker exit releases session handles and flows (`JsHostServiceHandler::worker_exited`, from the reader's end-of-stream, the reap paths and shutdown) | PASS packaged (killed this app's idle node worker: `closing its session handles handles=1`, `withdrawing its authorization flows flows=2`) and unit | follow-up |
| settings mounts | PASS (mount) | a808344f4 |
| directory-picker-auto mounts natively (host facts sampled once; native or browse backend applied) | PASS (packaged boot: failure gone) | 640506fb6 |
| permission-presets row bound to the desktop's native PermissionPresetService (the legacy module duplicated it and rejected the unconfined native shell) | PASS (packaged boot: failure gone; active 182 -> 183, warnings 8 -> 6) | 640506fb6 |
| hmr is not dev-only: dsh-base enables it for every profile (profile config reload). The desktop has no live profile reload at all: dsh-web publishes `pluginHmr` through `LiveLoader::reconcile`, apps/dsh does not, and the native `HmrPlugin` (crates/boot/hmr) has no production `Runtime`. Step 1 done: the desktop now publishes `pluginHmr` (DesktopLiveProfile reconciles a recomposed profile through `LiveLoader`), so plugin-manager changes no longer report restart required. Packaged proof through the Plugins page: enabling Custom plugin indexes logged `desktop profile reloaded live added=[plugin-market, ui-plugin-market]` and showed the Discover tab without a restart; disabling logged `removed=[ui-plugin-market, plugin-market]`. Step 2: native `HmrPlugin` now mounts on the desktop over the same reconcile (hmr mount failure gone); packaged proof: appending a row to cordis.patch.yml while the app ran logged `desktop profile reloaded live added=[probe-lazy]` about 10 s later (1 s poll plus debounce), no restart | PASS (plugin-manager live apply and config-file reload, packaged) | 49dd7141e, f57111fe9, this change |
| cli-account, mcp-account, upstream-skills: packages exist in the oracle source but are not copied into DSH.app/Resources, and the native crates (crates/connector/cli-account, crates/connector/upstream-skills, crates/mcp/mcp-account) have no Plugin or factory yet. Options: bundle the JS packages (packaging scripts, Devin's area) or port each to a native factory | OPEN (decision: bundle vs port) | - |
| Loader phase 2: lazy_candidate rows deferred behind registration snapshots, imported on first tool call, promoted to eager on mismatch | PASS (packaged: record, deferred, switch-off, mismatch boots; +11.5 ms median over 6 boots each) | this change; PLUGIN-LOAD-MODE.md |
| Warm-start stall: when `session/list` is answered by the early surface (cache valid for the composition fingerprint), no request demands activation, so the events stream never sends `ready` and a GUI on the empty landing page waits; opening a session (row render calls `desktop/activate`) wakes it. Replay harness workaround: a unique env var per launch forces a cold boot | OPEN (GPUI shell / host staging). Pre-existing: the Dec 7 binary stalls on its 2nd and 3rd warm launches | - |
| Item 1: compatibility mode default for market plugins; `!!js` anchor at the profile dir; version-gate reason; worker tool output checks | PASS packaged: base home 249/249 unchanged, tools diff empty; probe-c market fixtures no-fiber -> active; helloworld and hello-publisher now match the oracle; reserve recheck 19/20 valid rows matched before the hello-publisher fix | 21320f799, d09478994, f92c26aee, 322ddc252; PLUGIN-LOAD-MODE.md |

## Packaged performance measurement (2026-12-09)

Measured in the packaged `DSH.app` on this VM (macOS 26.6.2, arm64, Apple
M4 Pro Virtual, 16 GiB RAM). The measured `dsh-native` SHA-256 was
`7f743fc7336f74245bbea2feda1ce98f86035c0f36751131ee2546b703264d4e`, built
from branch head `39563d8357730ee4463ef12bd6e4f766132b8273`. The app home
was restored from the same stock template before every launch; `sudo -n
/usr/sbin/purge` ran before each measured launch. There was one unmeasured
preflight and five measured runs. Timing zero is the spawn of
`DSH.app/Contents/MacOS/launch`.

The workload reopened `session-976d9bd5-ad0c-4eac-8da6-e2273c302d77`: two
turns, with a final assistant response of 160 Markdown bullet lines; the
session JSONL is 69,355 bytes (22,200 bytes compressed). The scroll step
sent a 12-line wheel scroll at window coordinate `(1000, 500)` after five
seconds of settling. A separate frame capture of the same packaged binary
showed the transcript moving from lines 140-160 before the scroll to lines
132-154 after it (`scroll-before.png` / `scroll-after.png`).

| measurement | definition | median ms | p90 ms | samples ms |
|---|---|---:|---:|---|
| cold start to first paint | launch spawn -> `frame.first.presented` | 1116 | 1310 | 1093, 1115, 1116, 1117, 1310 |
| composer construction | launch spawn -> `input.ready` | 1070 | 1249 | 1047, 1069, 1070, 1071, 1249 |
| time to interactive (composer focus) | launch spawn -> `focus.ready` | 1173 | 1374 | 1152, 1173, 1173, 1193, 1374 |
| shell live | launch spawn -> `shell.live` | 2771 | 3028 | 2756, 2764, 2771, 2805, 3028 |
| transcript live | launch spawn -> `content.live` | 2782 | 3016 | 2745, 2760, 2782, 2794, 3016 |
| long-session scroll | `replay.scroll` -> next `scroll.presented` | 17 | 22 | 15, 17, 17, 18, 22 |

`focus.ready` is the first composer focus-in event, not proof that a
keystroke round-tripped; composer input correctness is verified separately.
`shell.live` and `content.live` are full session-readiness marks, not the
time-to-interactive mark. These are packaged-VM numbers, not real-Mac
numbers. The <=557 ms cold-start target remains unmet. Raw harness output
and the scroll frames are under
`docs/architecture/packaged-performance-2026-12-09/`.

## First-party Host rows failing natively that mount in the oracle desktop Host

| Row | Cause | Plan |
|---|---|---|
| directory-picker-auto | `loader.create`, `remove`, `store` | Loader projection; overlaps `__DSH_DIRECTORY_PICKER__` |
| hmr | `ctx.loader.internal` absent | Run Node with `--expose-internals` and expose `internal` |
| permission | Bash executor does not confine | Real sandbox wiring. Never a fake `sandboxMode` |
| cli-account, mcp-account, upstream-skills | Packages not bundled in DSH.app | Packaging |
| desktop-product-telemetry | `serviceVersion` missing | Pass the app version, as Electron does |

## Ordered queue

Owner rules: compatibility before performance; dmg signing last.

1. **Host ctx services.** The table above.
2. **Desktop preload bridge.** `window.dshDesktop`, plus `dshPlatform`, `__DSH_DIRECTORY_PICKER__`, `__DSH_HOST_PATHS__` and `__DSH_LOCALE__`, routed over WKScriptMessageHandler and present before boot so the client runs as desktop. It exposes only what the oracle preload exposes.
3. **Handoff P0.**
   - Token pipeline: `<link>`, adoptedStyleSheets and all 619 tokens.
   - Top-6 imperative services, plus the omitted first-party leaves from 004434454.
   - Anchor-rect and data-attr sync, plugin modals no longer hidden, and the `in_hole` drag fix.
   - Workflow `resolveExecutable`, and `/compact`.
4. **Load and unload.**
   - Activation trace.
   - Registration snapshot, with a Rust-served `plugins-boot.json`.
   - Deferred rows.
   - One shared on-demand worker with per-plugin scopes and lease-based idle unload.
   - LRU when memory is tight.
   - `worker_threads` isolation only for plugins that leak.
   - Benchmarks at 0, 50 and 500 installed, and with N plugins active, against opencode-rune.
5. **Market rescan for lazy-loading signals.** Approved by the owner for this purpose only; network use waits for the owner's confirmation in chat.
6. **Coverage map** of all 29k plugins, counted by repos and stars, with exclusions named.
7. **Handoff P1.**
   - Slot host per the decided design: auto plus per-region, escalating to whole window.
   - Top-12 unhosted slots, brand marks and `tool.call.toolview`.
   - UNDERLAY_VIEW.
   - True vibrancy per VIBRANCY-SIDEBAR-SPEC.
8. **Parity sweeps.**
   - Fetch-models dialog.
   - Sidebar collapse and expand, in whole-window, per-region and stock modes.
   - Full settings sweep.
   - Chat UI.
   - Shortcuts and menus.
   - Theme switching.
   - Locale.
   - Importing an oracle profile.
9. **Handoff P2.**
   - Keyboard, IME, paste and selection.
   - Persistent WKWebsiteDataStore.
   - Shadow DOM.
   - Gradients and transparent tokens.
   - Slot observation after 1 s.
   - High-z overlays.
   - Terminal vars and animations.
   - Drag and drop.
   - Context menus, toasts and onboarding.
10. **Performance.**
    - Cold input.ready from 967 ms to ≤557 ms; the WALLS targets are ≤280 ms cold and ≤150 ms warm.
    - Memory diet, and bounding the unbounded caches.
    - WebKit diet.
    - 120 fps scrolling under overlays.
11. **Security.**
    - Bridge surface matches the oracle preload.
    - Plugin permission boundaries.
    - Origin lock and CSP.
    - Secrets never in logs.
12. **Polish.**
    - Multi-window, if the oracle has it.
    - Updates and crash reporting.
    - Accessibility.
    - Offline and host-failure states.
13. **Quality.**
    - Zero-bug audit.
    - CI regression suite.
    - Architecture docs updated.
    - Real-Mac benchmarks.
    - Real Electron capture, once the owner allows it.
14. **Sign and package the dmg.** Last.

## Definition of done

From the handoff, section 9:
1. Every FORENSIC-DYNAMIC-TRACES section 2 acceptance row passes.
2. The market coverage curve reaches 100% of working plugins.
3. The startup gates are met, with constant cost from 0 to 500 plugins.
4. Memory stays within target in soak.
5. The zero-bug audit is closed.
6. Visual deltas are zero.
7. The vibrancy sidebar is built.
8. Only then, sign.

## Queue reclassified for the decided full-client approach (2026-12-08)

Code facts that bound every row:
- Mode selection is binary today: whole-window genuine Web client when enabled
  plugins together mutate >= 3 distinct shell regions (`FULL_CLIENT_REGIONS = 3`,
  `plugin_bridge_native.rs`), else the native shell. Per-region mode is designed,
  not built. A plugin touching 1-2 regions (for example a token-only theme) still
  goes through the native overlay path.
- The full client is the published npm closure, not workspace sources. Packaged
  runs still log `shell.overlay` / `conversation.input.model` "failed and
  abdicated" (`rankByName`). Slot rows are obsolete by design but blocked by
  bundle skew until that is gone.
- Evidence labels: **verified (packaged)** = checked against the oracle in the
  packaged app; **inferred** = same oracle code path, not yet checked. The only
  packaged parity datum is claude-style accent pixels, 1116 vs oracle 1107, with no
  token-pipeline work. That verifies one accent for one plugin, not 619 tokens.

| # | Item | Status | Evidence | Native-only stacks |
|---|------|--------|----------|--------------------|
| 1 | Theme token pipeline (619 tokens) | OBSOLETE for >=3-region stacks; superseded by per-region mode otherwise | verified (packaged) for the claude-style accent only; rest inferred | not needed (no plugin tokens) |
| 2 | Opaque occlusion fix | DONE | verified earlier | n/a |
| 3a | Bridge shims for sidebarRight/layout/uiSession/uiConversation/contextMenus/documentPreviews | OBSOLETE in full client; REDUCED to per-region boundaries | inferred | not needed |
| 3b | Host services behind them; slim-runtime first-party leaves regression (004434454) | STILL NEEDED | - | needed (New terminal/Browser tiles) |
| 4 | Anchor-rect + data-attr sync, modal hiding, `in_hole` drag | REDUCED: per-region boundaries only; unneeded in whole-window | inferred | not needed |
| 5 | Workflow resolveExecutable, /compact engine | STILL NEEDED | - | needed |
| 6 | Generic fallback slot host | OBSOLETE (oracle hosts slots) once bundle skew is fixed; per-region mode replaces it for 1-2 region plugins | inferred; blocked by bundle skew | not needed |
| 7 | Top-12 unhosted slots, brand marks, tool.call.toolview, composer slots | OBSOLETE, same condition as 6 | inferred; blocked by bundle skew | not needed |
| 8 | UNDERLAY_VIEW | UNKNOWN: unneeded only if wallpaper plugins escalate to whole-window | needs a native-wall packaged shot | not needed |
| 9 | Vibrancy sidebar; traffic lights | traffic lights DONE; vibrancy STILL NEEDED | traffic lights verified earlier | needed |
| 10 | True vibrancy, then tuned blur | STILL NEEDED; now also owns the transparent window backing from row 15 | - | needed |
| 11 | Keyboard/IME/paste | STILL NEEDED, P0: typing into the full client is scrambled and Cmd+V is dead (TextEdit control is clean). Reshaped as key routing plus an Edit menu into the WKWebView | verified (packaged) bug | needed for the WKWebView composer |
| 12 | Selection mirror | REDUCED: per-region boundaries only | inferred | not needed |
| 13 | Persistent plugin storage | likely DONE: default persistent WKWebsiteDataStore, no nonPersistent store in code; bigger stakes now (the whole client lives there) | inferred; verify indexedDB survives restart | n/a |
| 14 | Shadow DOM scan in plugin_theme.js | OBSOLETE with 1 | inferred | not needed |
| 15 | Gradients / literal transparent tokens | rendering OBSOLETE in the full client; window transparency moves to 10 | inferred | not needed |
| 16 | Continuous slot observation; high-z overlays | OBSOLETE in the full client; per-region mode must keep them | inferred | not needed |
| 17a | Terminal theme vars | OBSOLETE in the full client (web terminal) | inferred | native terminal keeps its own theme |
| 17b | Animation bridging | OBSOLETE in the full client | inferred | not needed |
| 17c | Drag-drop | REDUCED: native file-drop into the WKWebView is still a host job | - | needed |
| 17d | Context-menu endpoints, toasts/notifications | REDUCED: OS-level notifications and native menus stay host jobs | - | needed |
| 17e | settings.onboarding | OBSOLETE in the full client | inferred | needed natively |
| 18 | Cold start <=557 ms | TARGET MISSED / MEASURED in the packaged app: first paint 1116 ms, composer focus 1173 ms, composer construction 1070 ms median; full shell live 2771 ms median. Long-session scroll presentation 17 ms median | packaged-performance-2026-12-09 | needed |
| 19 | Memory diet | STILL NEEDED, larger: full client adds a whole WebKit process | - | needed |
| 20 | Zero-bug audit | STILL NEEDED | - | needed |
| 21 | State-2 DOM twins | OBSOLETE (superseded by decision) | decision | not needed |
| 22 | Market migration, 500-plugin scale, soak | STILL NEEDED | - | needed |
| 23 | Visual parity extraction diff | REDUCED for plugin stacks; STILL NEEDED at full size for the native default | - | needed |
| 24 | DMG signing, last | SCRIPTS READY, final artifact intentionally not produced here: one command signs 20 bare Mach-O files with hardened runtime/entitlements, preserves 2 notarized Computer Use helpers, creates the Finder drag-install layout, signs/notarizes/staples the dmg; structural ad-hoc signing verified the packaged bundle and a test dmg round trip preserved icon positions (170,205)/(490,205) | tools/PACKAGING.md; build-dsh-app.sh; package-dmg.sh; sign-dsh-app.py; make-dmg.sh | final run on a credentialed Mac |

Backlog items not in section 5:
- STILL NEEDED: host ctx-service gaps (partly done: sessionPersistence, authorization, credentials.modifyRecord, sessions.flush); dshDesktop bridge; coverage map; lazy load/unload and benchmarks (rescan running); Fetch-models parity; sidebar collapse parity test; settings/chat/shortcuts/theme switching/locale/profile import sweeps (native is the default mode, so full size); Command Code key end to end; security, polish, quality, CI, docs, real-Mac benchmarks; re-checks of codex-ui, liang-skin, wallpaper-engine.
- REDUCED: `in_hole` drag (with 4).

Work the approach adds (not in the original queue):
- Per-region mode itself (detector per region, boundary sync); it replaces 1, 6, 7, 14, 16 for 1-2 region plugins.
- Detector accuracy (region classifier on the rescan corpus), escalation transitions, the settings off-switch.
- Bundle parity with the oracle (the `rankByName` skew).
- Full-client startup budget and WebKit memory.

### Remaining work and agent-hours (diagnosed items only)

| Work | Agent-hours |
|------|-------------|
| Bundle skew fix (publish/rebundle closure to oracle versions) | 3-6 |
| Remaining host ctx gaps (directory-picker loader, hmr internals, telemetry, unbundled packages, handle cleanup on worker exit) | 8-14 |
| dshDesktop bridge | 6-10 |
| Workflow resolveExecutable + /compact | 3-6 |
| Coverage map + lazy classification from rescan | 4-8 |
| Lazy load/unload + snapshot replay + benchmarks | 16-30 |
| Per-region mode + detector accuracy + off-switch | 14-24 |
| Vibrancy (true, both sidebars) | 6-10 |
| Slim-runtime leaves regression | 2-4 |
| Parity sweeps (Fetch models, sidebar collapse, settings, chat, shortcuts, theme, locale, profile import) | 14-24 |
| Cold start + memory diet | 12-24 |
| Zero-bug audit remainder | 10-18 |
| Security, CI, docs, real-Mac benchmarks, packaging + signing | 8-14 |
| **Total (diagnosed)** | **106-192** |

Unbounded until diagnosed (no hours claimed): composer typing scramble and paste (P0); UNDERLAY_VIEW; desktop turn composer without profile services (blocks image-offload stage 2 on desktop); real permission sandbox.
