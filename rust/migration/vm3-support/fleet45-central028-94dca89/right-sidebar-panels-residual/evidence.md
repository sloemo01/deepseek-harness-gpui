# Fleet45 right-sidebar panels residual validation

Lane: `right-sidebar-panels-residual`  
Candidate: `94dca89161d346718661593dcac0d0b06be36273` (`devin/vm3-central6eebbc-ui-validation`, central028 integration; manifest central short `028c2cb85`)  
Oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Verdict: **fail — 8 lane-relevant defects remain residual or narrowed-residual; no lane-relevant defect is proven fixed.**

## Runtime freshness and timing

`/Users/devin/dsh-fleet45-runtime/build-manifest.json` names the exact candidate. `logs/binary-verification.json` verifies before runtime consideration:

- built at `2026-11-29T06:01:22.763363+00:00`
- `dsh-gpui` sha256 `5311fb821a3df62232ba7e1f7a9a9fd6367cd1ceb189e460af456ce3c76c9c8f`, size `58362464`
- `dsh` sha256 `e3ab2e75bf9c8fe9a5e3835c134476f0238ec1ceb3d524620738c95bd363f73e`, size `59586688`

This lane itself **did not launch** `dsh`/`dsh-gpui`. It attempted to serialize through `/tmp/dsh45-runtime-lock` from `2026-11-29T06:08:38Z` to `06:17:01Z` (`logs/ui-lock.log`), but other live lanes continuously held it. No lock was stolen or removed and no process tree was launched by this lane.

Exact-candidate runtime corroboration is copied with provenance from serialized sibling lane `right-sidebar-start-cards-residual`, which held the same lock `06:11:03Z`-`06:11:57Z`, launched the same verified `dsh-gpui` at `06:11:03Z`, and captured the start guide at `06:11:54Z`:

- `logs/crosslane-start-cards-runtime-summary.json`
- `logs/crosslane-start-cards-actions.jsonl`
- `screenshots/crosslane-11-start-guide-rightcrop540.png`
- `screenshots/crosslane-11-cards-zoom.png` sha256 `be6a82427a5972b2649ce3522714fabbf9b680137b02e6e57718ed0fb63b122d`
- `screenshots/crosslane-11-files-chip-zoom.png` sha256 `b5011b5b31cbc2773eabeda9928ed296e7c861c64fb8f751f67a7b45144b3174`

That capture shows exactly three cards in direct sequence: **Workspace files, New terminal, More tools**. No Browser card is visible. A first-run Preview Notice overlays the left side of the column, but the copied card zoom still preserves card count/order/right shortcut chips. Because this lane could not re-drive the shell, shell echo/default input is assessed statically/residually rather than claimed as a fresh runtime result.

## Candidate drift since fleet44

`logs/fleet44-to-fleet45-relevant-diff.log` compares `2675a9da...` with exact candidate `94dca891...` over relevant paths. Since fleet44:

- no `ui-sidebar-browser` file changed;
- no `ui-sidebar-right` file changed;
- right-sidebar portions of integrated `main.rs` did not materially change (the main.rs diff in this path set is model-picker work);
- terminal changes concentrated in xterm input/selection/theme, not missing-state integration or startup coalescing;
- no `ui-layout` change occurred.

Thus fleet44 conclusions were revalidated mechanically rather than copied.

## Defect evidence

### RSP-001 — residual critical — Browser remains absent from fresh access paths

Oracle refs:

- `packages/client/ui-sidebar-browser/src/client/definition.tsx:22-25` defines Browser order 30 with `browser.new`.
- `packages/client/ui-sidebar-browser/src/client/index.ts:48-55,62` defines desktop primary-T / web primary-alt-T and registers the page.
- `packages/client/ui-sidebar-right/src/client/tabs/guide/GuideBody.tsx:143-173` renders all new-page entries in order and then appends More tools.

Rust exact refs:

- `rust/apps/dsh-gpui/src/main.rs:16398-16546` builds Workspace files, New terminal, More tools; no Browser row.
- `main.rs:16553-16558` still has `let menu_entries: [SidebarMenuEntry<'_>; 0] = []`.
- `main.rs:21130-21164` has no `browser.new`/`NewBrowser` binding; `secondary-t` opens `NewTerminal`, occupying the oracle Browser shortcut.
- `logs/static-mechanical-checks.log` shows no `guide-entry-browser`, `browser.new`, or `NewBrowser` production access path.

Runtime corroboration: exact-candidate cross-lane card zoom shows three cards, no Browser. The candidate is still inaccessible through fresh guide/menu/shortcut access.

### RSP-002 — residual critical — Browser panel has no real web carrier/load completion

Oracle refs:

- `packages/client/ui-sidebar-browser/src/client/view/BrowserBody.tsx:116-129` mounts the carrier implementation.
- `IframeImpl.ts:84-98` and `ElectronWebViewImpl.ts:52-85` supply real iframe/webview carriers and report loaded/failed events.

Rust exact refs:

- `rust/crates/client/ui-sidebar-browser/src/units/u169b/frame.rs:56-77` explicitly says the memory implementation deliberately does not render web content and native carrier integrations consume/report completion.
- `frame.rs:176-221` only appends generation-tagged `BrowserRenderRequest` values.
- `rust/crates/client/ui-sidebar-browser/src/units/u169b/view.rs:296-386` renders a native placeholder/loading/restore shell, not web content.
- `logs/static-mechanical-checks.log` shows `pending_requests` and completion handlers occur only in declarations, forwarding, and unit tests; no integrated GPUI/native production carrier consumes them.

Result: even if Browser is opened programmatically, submitted pages remain blank/loading rather than rendering web content or completing load state.

### RSP-003 — residual major — integrated missing-terminal recovery state absent

Oracle ref: `packages/client/ui-sidebar-terminal/src/client/terminal.tsx:31-45` renders centered artwork, `role=alert` missingTerminal copy, and a primary New terminal action before any terminal screen.

Rust exact refs:

- `rust/crates/client/ui-sidebar-terminal/src/units/u168c/view.rs:295-338` contains an oracle-like `TerminalBodyView` missing state.
- Exact integrated `rust/apps/dsh-gpui/src/main.rs` does not reference `TerminalBodyView`, `terminal-new-missing`, or `MissingTerminal` (see `logs/static-mechanical-checks.log`).
- `main.rs:16006-16019` maps issue/error into the generic bottom error instead.

A terminal whose backing process is no longer retained therefore falls into normal/blank screen plus footer error, without centered recovery artwork/button or the oracle in-place replacement semantics.

### RSP-004 — residual/narrowed major — unknown tab kind falls through to Start guide

Oracle refs:

- `packages/client/ui-sidebar-right/src/client/shell/SidebarRight.tsx:231-248` uses `TabSlot`, whose fallback is localized `tab.unavailable` at line 247.
- `packages/client/ui-sidebar-right/src/client/stores.ts:247-259,319-335` intentionally seeds the default/guide page when an empty dock expands.

Rust exact refs:

- `u161a/controller.rs:135-143` similarly seeds a guide when expanding an empty dock — this part is correct and not a defect.
- `main.rs:16167-16182` special-cases files/text/browser, then sends every other `active_tab_kind` into the Start-guide rendering branch.

The fleet44 claim is narrowed: ordinary empty/collapsed behavior is not defective. The residual defect is only the missing unknown-kind unavailable fallback.

### GEO-002 — residual medium — Workspace files shortcut mismatch

Oracle refs: `packages/client/ui-sidebar-files/src/client/index.ts:130-139` makes desktop `primary+P` and web `primary+alt+P`; `GuideBody.tsx:133,156` gets chips through accelerator metadata.

Rust exact refs:

- `main.rs:16388-16458` hardcodes macOS guide chips to `⌥`, `⌘`, `P`.
- `main.rs:21130-21164` effective native binding for workspace files is `secondary-shift-f`.

Exact cross-lane runtime zoom visibly shows `⌥ ⌘ P`. Oracle desktop expectation is `⌘P`; neither candidate display nor effective binding matches it.

### GEO-003 — residual medium — overflow uses unsafe plain centering

Oracle ref: `GuideBody.module.css:4-28` uses `justify-content: safe center` plus `.guide::after` collapsible 10% trailing basis.

Rust exact refs:

- `main.rs:16182-16192` uses `justify_center` in the scrollable guide column.
- `main.rs:16613-16617` does implement the 10% trailing spacer.

The trailing spacer alone is not enough: when content overflows, plain centering can clip leading capsules instead of switching to start alignment.

### GEO-004 — residual medium — existing Files reveal does not close source guide

Oracle ref: `GuideBody.tsx:138-142` calls `openTab(kind,{replaceTab:true})` then `tab.actions.close()` unconditionally.

Rust exact ref: `main.rs:13902-13943`; when an existing tab is found, lines 13910-13914 select/expand and `return` before the later guide-close block.

Reproduction: keep Files already open, reopen the guide, click Workspace files. The guide remains in the candidate but closes in the oracle.

### TERM-001 — residual major — fresh terminal can mount read-only due uncoalesced startup work

Oracle refs:

- `packages/api/terminal-controller/src/client/model.ts:124-134` returns an existing creation/loading promise before starting refresh.
- `packages/api/terminal-controller/src/terminal.ts:93-121` gives each new attachment input control and broadcasts control state.

Rust exact refs:

- `rust/crates/api/terminal-controller/src/units/u004c/client.rs:152-155` starts refresh when the model is created.
- `u004c/model.rs:164-190` mount can start refresh again.
- `u004c/model.rs:189-264` has no oracle creation/loading promise join; `u004c/model.rs:303-370` then adopts/connects through generations that can overlap.

Fleet44 runtime captured the symptom “This view is read-only. Take control” for a fresh terminal before typing. At exact fleet45 candidate the implicated startup code is unchanged; the terminal-basic static lane independently reached the same conclusion as its T45-8. Because this lane could not re-drive shell echo before the shared-lock deadline, this is classified as residual static evidence plus unchanged fleet44 runtime symptom, **not** as a fresh runtime confirmation.

## Positive/pass checks

- Shell chooser missing/blank/error states are much better aligned: `main.rs:16233-16340` implements loading, error+retry, empty state, selected rows, and exact 34px row geometry matching the oracle shape.
- Right-sidebar default width is not a defect: `main.rs:20535-20540` uses `RIGHTBAR_DEFAULT_RATIO 0.45`; oracle `packages/client/ui-layout/src/client/columns.ts:27-33` uses min 300, max ratio 0.7, default ratio 0.45, and `compute_columns` clamps accordingly. In a 1280px window the requested right width is 576px, matching fleet44 runtime measurement.
- Basic guide card geometry matches oracle: 380px width, 56px minimum height, 14px gap, 20px horizontal/14px vertical padding, and 26px icon boxes in candidate mirror oracle CSS.
- Empty collapsed-sidebar seed behavior is correct, as explained under RSP-004.

## Reproduction matrix

See `pass-fail-matrix.json` for machine-readable pass/fail rows and `result.json` for complete structured detail.

## Artifact/constraint compliance

No product source was edited. No commits, pushes, PRs, branch switches, worktrees, cargo builds, broad test suites, dependency installs, or runtime lock theft occurred. Artifact contents are screenshots/logs/JSON/small scripts/small numbered excerpts only. This lane launched no process tree, so there was no lane-owned process or `/tmp/dsh45-right-sidebar-panels-runtime` state to clean.
