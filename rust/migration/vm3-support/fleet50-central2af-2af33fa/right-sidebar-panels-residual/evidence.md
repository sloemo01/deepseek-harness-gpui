# Fleet50 right-sidebar panels residual validation

Lane: `right-sidebar-panels-residual`  
Candidate: `2af33fae601a4cfcadca2582fa313f4737286564` (`Keep browser resize observers safe across session navigation`)  
Oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Verdict: **fail — all 8 fleet45 lane-relevant defects remain residual at the exact candidate; several adjacent central remediations landed, but none removes the lane defect.**

## Runtime freshness and serialization

`/Users/devin/dsh-fleet50-runtime/build-manifest.json` was absent during the first probes (`logs/runtime-manifest-poll.jsonl`, 2026-11-29T08:43:40Z through 08:50:30Z), then appeared before the lane finished. At 2026-11-29T08:53:40Z the exact fresh binaries were verified in `logs/binary-verification.json`: `dsh-gpui` built at `2026-11-29T08:51:23.639205+00:00`, sha256 `80f54590a62bf7b1de56a4bc7c7ec55eb0a0d49597e6c73cc76faaa569e3f08f`, size 59,251,584, candidate commit exact.

The lane then attempted `/tmp/dsh50-runtime-lock` without stealing it (`logs/ui-lock.log`). The lock remained continuously owned by other fleet50 lanes during the bounded wait; this lane never acquired it, launched no `dsh`/`dsh-gui`/app process, captured no screenshot, and created no runtime state. Runtime is therefore **blocked by lock contention**, not by stale binaries. No fleet45/46/47/48/49 binary or screenshot was treated as current evidence.

Runtime unavailability does not make the outcome inconclusive: every failed row below is a direct exact-source oracle mismatch that a screenshot cannot excuse.

## Candidate drift since fleet45

`logs/fleet45-to-fleet50-relevant-diff-stat.txt` and `logs/fleet45-to-fleet50-terminal-browser-focused.diff` show relevant central movement:

- `ui-sidebar-browser/view.rs` changed visually (toolbar sizing/colors/address treatment), but `frame.rs` and the carrier boundary did not;
- terminal-controller remediation changed close/dispose ownership and added close/create ordering;
- `ui-sidebar-right` and `ui-sidebar-terminal` view integration did not change;
- the targeted access-path, fallback, shortcut, safe-centering, and existing-tab early-return code remains mechanically present/absent as detailed below.

Thus fleet45 conclusions were revalidated against exact `git show 2af33fae...` source, not copied.

## Defect evidence

### RSP-001 — residual critical — Browser remains absent from fresh right-sidebar access paths

Oracle refs:

- `packages/client/ui-sidebar-files/src/client/definition.tsx:31-38`: Workspace files guide order 10.
- `packages/client/ui-sidebar-terminal/src/client/index.ts:72-75`: terminal guide order 20.
- `packages/client/ui-sidebar-browser/src/client/definition.tsx:22-25`: Browser guide order 30 with `browser.new`.
- `packages/client/ui-sidebar-browser/src/client/index.ts:48-62`: desktop `primary-T` browser shortcut and `sidebarRight.openTabFromTarget('browser', ...)`.
- `packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.tsx:143-173`: all visible registered entries render in order before More tools.

Exact candidate refs:

- `rust/apps/dsh-gpui/src/main.rs:16368-16463`: constructs Workspace files and New terminal cards only.
- `main.rs:16464-16518`: constructs More tools; `menu_entries` is `[SidebarMenuEntry<'_>; 0] = []`.
- `main.rs:16524-16529`: a `browser:` menu action can call `open_browser_page`, but no entry produces such an id.
- `main.rs:21001-21010,21057-21068`: no Browser action/binding; `secondary-t` is bound to `NewTerminal`, occupying the oracle Browser shortcut space.
- `logs/static-mechanical-checks.log`: exact grep has no `browser.new`, `NewBrowser`, or `guide-entry-browser` in GPUI main.

Reproduction: launch native GPUI, select/create a session, expand the right dock/Start guide. Oracle order is Workspace files, New terminal, Browser, then More tools. Exact candidate source can only produce Workspace files, New terminal, More tools. Browser remains reachable only through restored/programmatic state, not fresh guide/menu/shortcut access.

### RSP-002 — residual/cosmetically changed critical — Browser panel still has no real web carrier/load-completion consumer

Oracle refs:

- `packages/client/ui-sidebar-browser/src/client/view/BrowserBody.tsx:62-70,116-129`: `mount()` attaches a provider presentation to the viewport.
- `packages/client/ui-sidebar-browser/src/client/pages.ts:11-18`: iframe presentation reports loaded/failed into the frame.
- `packages/client/ui-sidebar-browser/src/client/electron/pages.ts:14-21`: Electron webview presentation attaches/detaches a real guest.

Exact candidate refs:

- `rust/crates/client/ui-sidebar-browser/src/units/u169b/frame.rs:66-77`: explicitly says the memory frame deliberately does not render web content and native carriers must consume `pending_requests`.
- `frame.rs:176-221`: load handlers exist, but navigation only appends generation-tagged `BrowserRenderRequest` values.
- `rust/crates/client/ui-sidebar-browser/src/units/u169b/view.rs:280-303`: `browser-native-viewport` is a GPUI `div` whose content is only `loading` or empty text.
- `view.rs:363-375`: with no target it overlays only the start placeholder.
- `logs/static-mechanical-checks.log`: every `BrowserRenderRequest` occurrence in `rust/` is inside `frame.rs` or the module re-export; no production consumer exists.

Central changed browser toolbar/visual parity in `view.rs`; it did not add a webview/iframe/native carrier or a load-completion consumer. A programmatically opened/submitted page still cannot display web content or complete loading through a real carrier.

### RSP-003 — residual major — integrated missing-terminal recovery state is absent

Oracle ref: `packages/client/ui-sidebar-terminal/src/client/terminal.tsx:31-45` returns centered artwork, `role=alert` missingTerminal copy, and a primary New terminal replacement before ordinary screen rendering.

Exact candidate refs:

- `rust/crates/client/ui-sidebar-terminal/src/units/u168c/view.rs:295-338` contains an oracle-like `TerminalBodyView` missing state.
- `logs/static-mechanical-checks.log`: exact integrated `rust/apps/dsh-gpui/src/main.rs` has no `TerminalBodyView`, `terminal-new-missing`, or `MissingTerminal` use.
- `main.rs:15980-15994`: integrated terminal issues/errors are appended as a generic bottom failure strip after normal terminal screen rows.

A restored terminal whose backing Host terminal is gone therefore does not receive the oracle's centered recovery/artwork/replacement action; it can render blank rows plus a generic footer failure.

### RSP-004 — residual/narrowed major — unknown tab kinds still fall through to Start guide

Oracle refs:

- `packages/client/ui-sidebar-right/src/client/shell/SidebarRight.tsx:231-248`: `TabSlot` fallback renders localized `tab.unavailable` for an unregistered kind.
- `packages/client/ui-sidebar-right/src/client/stores.ts:247-259,319-335`: expanding an empty dock intentionally seeds the default guide.

Exact candidate refs:

- `rust/crates/client/ui-sidebar-right/src/units/u161a/controller.rs:135-143`: empty-dock expansion also seeds guide; this part is correct and is **not** counted as a defect.
- `rust/apps/dsh-gpui/src/main.rs:16109-16156`: candidate special-cases files/text/browser. `tab.unavailable` is used only for an unresolved text resource or missing browser key.
- `main.rs:16153-16588`: every other active kind enters the final `else` that constructs the Start guide. There is no unknown-kind branch.

The narrowed fleet45 defect remains exact: an unknown/restored plugin kind is misrendered as the guide rather than `tab.unavailable`.

### GEO-002 — residual medium — Workspace files shortcut display and binding mismatch

Oracle refs:

- `packages/client/ui-sidebar-files/src/client/index.ts:130-139`: desktop default is `primary+P` (`⌘P` on macOS); web uses `primary+alt+P`.
- `packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.tsx:133,156`: guide chips derive from shortcut metadata.

Exact candidate refs:

- `rust/apps/dsh-gpui/src/main.rs:16358-16367`: macOS guide chips are hardcoded to `⌥`, `⌘`, `P`.
- `main.rs:21001-21010,21057-21068`: effective native binding is `secondary-shift-f` for `ToggleFiles`; no `⌘P` workspace-files binding exists.

Both the displayed shortcut and actual key command mismatch the desktop oracle.

### GEO-003 — residual medium — overflow still uses unsafe plain centering

Oracle ref: `packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.module.css:4-28` uses `justify-content: safe center` plus a collapsible 10% trailing basis.

Exact candidate refs:

- `rust/apps/dsh-gpui/src/main.rs:16153-16166`: scrollable guide column uses plain `.justify_center()`.
- `main.rs:16585-16587`: the 10% trailing spacer exists.
- `logs/static-mechanical-checks.log`: no safe-center equivalent exists in the candidate right-sidebar/main code.

When content overflows, plain centering can clip leading capsules rather than switching to start-aligned overflow. The spacer alone does not satisfy the oracle behavior.

### GEO-004 — residual medium — revealing an existing page still returns before closing source guide

Oracle ref: `packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.tsx:138-142` calls `openTab(kind,{replaceTab:true})` and then closes the source guide unconditionally.

Exact candidate ref: `rust/apps/dsh-gpui/src/main.rs:13878-13910`. When `open_dock_page` finds an existing tab, lines 13886-13890 select/expand and `return` before the guide-close block at 13903-13908, which only runs after opening a new tab.

Reproduction: keep Files open, reopen/show Start, click Workspace files. Oracle reveals Files and closes guide; candidate reveals Files but leaves the source guide occurrence open.

### TERM-001 — residual/adjacent-remediation major — fresh terminal startup still is not coalesced like the oracle

Oracle refs:

- `packages/api/terminal-controller/src/client/model.ts:124-152`: `refresh()` returns the existing `this.loading` promise, so factory and mount startup join one operation.
- `packages/api/terminal-controller/src/terminal.ts:93-121,170-176`: each new attachment receives input control and the Host broadcasts control state.

Exact candidate refs:

- `rust/crates/api/terminal-controller/src/units/u004c/client.rs:144-161`: `ClientTerminals.view` spawns `refresh()` before returning the view.
- `rust/apps/dsh-gpui/src/terminal.rs:251-259`: `TerminalPresentation.mount` calls `view.mount()` once for the occurrence.
- `rust/crates/api/terminal-controller/src/units/u004c/model.rs:164-190`: mount can spawn `refresh()` when the snapshot is still idle.
- `model.rs:189-264`: `refresh()` uses only `operation_lock`; there is no stored loading promise/future for a second caller to join.
- `model.rs:303-370`: the second sequential refresh can adopt/connect through another generation.

The fleet50 central diff did add close/dispose joining and a close/create critical-section join (`model.rs:693-730`); that is adjacent remediation, not a fix for startup coalescing. The read-only-on-fresh-terminal race mechanism remains. Because no fleet50 runtime binary existed, this row is exact static mechanism plus unchanged fleet45/fleet44 symptom history, not a fresh runtime screenshot claim.

## Positive/pass checks

- Shell chooser missing/blank/error states remain aligned statically: `main.rs:16177-16324` implements loading, error+retry, empty, selected rows, a 20px trigger, and 34px rows matching the oracle shape in `TerminalGuide.tsx:24-82`/`TerminalGuide.module.css:1-12`.
- Normal right-dock default geometry is not a defect statically: candidate `rust/crates/client/ui-core/src/layout/mod.rs:19-21` exactly matches oracle `columns.ts:27-33` (`300`, `0.7`, `0.45`), and `main.rs:20402-20407` uses the 45% first-open fallback when width is not customized. No fresh pixel measurement was possible.
- Basic guide card literals match: 380px width, 56px minimum height, 14px gap, 20px horizontal/14px vertical padding, and 26px icon boxes (`main.rs:16368-16463`) mirror oracle CSS.
- Empty collapsed-sidebar guide seeding is correct, as narrowed under RSP-004.

## Machine-readable evidence

- `logs/static-oracle-comparison.json`: row-level mechanical oracle/candidate comparison.
- `pass-fail-matrix.json`: pass/fail matrix with reproduction steps.
- `logs/static-mechanical-checks.log`: exact grep evidence.
- `logs/fleet45-to-fleet50-terminal-browser-focused.diff`: central remediation drift relevant to browser/terminal.
- `excerpts/`: small numbered exact-candidate and oracle excerpts with source line numbers.
- `logs/runtime-manifest-poll.jsonl` and `logs/ui-lock.log`: runtime freshness/serialization record.

## Artifact/constraint compliance

No product source was edited; no commits, pushes, PRs, branch switches, worktrees, cargo builds, broad tests, dependency installs, or runtime lock theft occurred. Artifact contents are JSON/logs/small scripts/small numbered source excerpts only. No binaries, node_modules, payload caches, target dirs, extraction trees, or large runtime state were copied. `/tmp/fleet50-rsp-extract` is transient validation scratch and contains only small text excerpts.
