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
| checkpoint flush awaits durable SessionPersistenceRuntime flush | PASS (mount + unit 12/12). Behaviour NOT yet proven: needs a packaged tool turn killed mid-dispatch with the pre-dispatch prefix on disk, on native-cs and native-stock | b347d4a36 |
| ctx.sessionPersistence worker projection (create/open/flush/stat/list + handle ops), owner installed before rows boot | PASS (mount: workspace, schedule, message-feedback; JSONL round-trip test) | this change |
| ctx.authorization.registerFlow projection (worker runner, native AuthorizationService; session commit/notify/prompt proxied; cancel aborts the runner) + pre-boot credentials/* owner | PASS (mount: deepseek-account). Flow run not yet exercised end to end in the packaged app | this change |
| Call-time surface of newly mounting rows: authorization.begin (sign-in; interaction notify/prompt via worker functions, signal aborts), credentials.modifyRecord (worker mutator under the store lock), sessions.flush (store notify + awaited persistence flush) | PASS (compile + unit; no failures in packaged probe). Not yet driven through a real sign-in | this change |
| compaction-image-offload native factory, stage 1 (image/offload message projection) | PASS (mount, native; admission tests 9/9). Stage 2 recovery hooks OPEN | this change |
| Composer input in the packaged app (P0, blocks every packaged turn check). Control: the same cliclick sequence types colon text and Cmd+V pastes correctly in TextEdit, so it is an app bug. Observed: a typed prompt arrives scrambled/truncated ('...its output.' -> 'uotput.'), Cmd+V inserts nothing. Lead: the app installs no menu bar (no set_menus), so no Edit menu sends paste:/selectAll: to the WKWebView; typing reorder still undiagnosed | OPEN | - |
| Open: worker session handles are not released when the worker exits or a plugin is disposed (must land before lazy unload); image-offload recovery hooks (agent/request-error, compaction/summary-error) have no native seam and the worker never dispatches agent/request-error | OPEN | - |
| settings mounts | PASS (mount) | a808344f4 |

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
