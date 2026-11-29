# fleet60 browser-status-pill-placement evidence

Candidate: `d6e23593aa48c69ef4e823a842eaddb61d2ad200`  
Lane verdict: **FAIL** (3 defects). Runtime browser clone DOM capture: **blocked** by exact-binary WebUI 404; static exact-source evidence is decisive.

## Scope interpretation

This lane is the DirectoryBrowser Browser/WebUI status pill: the floating slow-scan `Loading…` pill and the bottom truncated/error status rows. Early scratch work incorrectly examined the settings connection indicator; those scratch excerpts were deleted and are not evidence here.

## Binary/runtime provenance

- Manifest: `/Users/devin/dsh-fleet60-runtime/build-manifest.json`
- Manifest candidate: `d6e23593aa48c69ef4e823a842eaddb61d2ad200`, matched exactly
- Manifest built at: `2026-11-29T15:20:18.665153+00:00`
- `/tmp/dshcentralrel-target/release/dsh` sha256 `39d7ac0d09629d5f2720aa41f64630f1223db53579f93c904d6fe260a940b35a`, matched
- `/tmp/dshcentralrel-target/release/dsh-gpui` sha256 `15935f9946dc94184203e6efcdab01abc7d6260f40663d89277515c441e4f892`, matched
- Local mtimes (`2026-11-29T07:09:53`/`07:10:09` local) differ textually from manifest UTC mtimes (`15:20:18Z`); hashes and sizes match, so the exact copied release binaries were used.
- Runtime lock `/tmp/dsh60-runtime-lock` was acquired by mkdir for every browser/dsh measurement; owner/pid files were written and removed. Runtime temp state `/tmp/dsh60-browser-status-pill-placement` was removed (`runtime_summary.runtime_state_removed=true`).

Exact command entry points are in `commands.txt`; timestamped actions are in `logs/runtime-actions.jsonl` and `runtime-summary.json`.

## Oracle runtime measurements

Harness: actual TS `DirectoryBrowser.tsx`, actual CSS module and oracle theme styles, run through Vite with controlled `listDirectory` states. Measurements are in `screenshots/oracle-dom-measurements.json`.

Observed transition:

| time after scan start | Loading pill count |
| ---: | ---: |
| 93 ms | 0 |
| 184 ms | 0 |
| 297 ms | 0 |
| 356 ms | 1 |
| 610 ms | 1 |

Observed loading-pill geometry in a 1120×650 viewport:

- dialog: 680×500 at x=220,y=75
- content: x=220,y=160,w=680,h=346, `position:relative`, padding `16px 16px 16px 24px`
- pill: x=816,y=476,w=68,h=22
- computed: `position:absolute`, `right:16px`, `bottom:8px`, padding `2px 8px`, font `12px/18px`, color `rgb(97,102,107)`, background `rgb(255,255,255)`
- derived insets: exactly 16 px right and 8 px bottom inside content; it overlaps the Miller row rather than shifting it
- text: `Loading…`

Bottom rows measured:

- truncated: x=244,y=464,w=640,h=26, static, padding `4px 120px 4px 4px`, 12/18, secondary color
- error: same geometry, error color

Screenshots:

- `screenshots/oracle-loading-before-300ms.png`
- `screenshots/oracle-loading.png`
- `screenshots/oracle-truncated.png`
- `screenshots/oracle-error.png`

## Exact-source comparison

Oracle refs:

- `packages/client/ui-directory-picker-browse/src/client/DirectoryBrowser.tsx:91` — `SLOW_SCAN_DELAY_MS = 300`
- `DirectoryBrowser.tsx:279-287` — `loading`, `slowScan`, per-scan window state
- `DirectoryBrowser.tsx:651-662` — timer sets `slowScan` only after 300 ms and resets per scan
- `DirectoryBrowser.tsx:952-953` — `Loading…` renders with `role="status"` and classes `status + loadingFloat`
- `DirectoryBrowser.module.css:202-215` — content is the positioning anchor
- `DirectoryBrowser.module.css:310-327` — bottom status/error rows: padding 4px, reserved right padding 120px, 12/18
- `DirectoryBrowser.module.css:329-344` — floating pill: absolute right 16/bottom 8, padding 2px 8px, layer-2 background

Candidate refs and defects:

1. **BSP-001 critical/new — Rust Leptos WebUI lacks the pill/state transition.** `browser_app.rs:4546-4569` sets `directory_opening`, awaits `directoryPicker/list`, and only then assigns `directory_browse`; `DirectoryBrowserDialog` is conditional on `browse.get()` at `browser_app.rs:5445-5453`. Inside `.dp-content`, only truncated and error are emitted at `browser_app.rs:5530-5531`. Exact-source grep found no `browser.loading`, no slow-scan timer, and no `loadingFloat`/`dp-loadingFloat` style in the Leptos implementation. Thus the oracle's visible `Loading…` state cannot exist.
2. **BSP-002 major/new — GPUI u145b loading indicator geometry is wrong if that static unit is used.** It has the right 300 ms timer (`u145b/mod.rs:31`, `view.rs:162-180`), but renders the indicator as an ordinary child after columns with only `.px(24)` at `view.rs:709-718`; no absolute bottom-right placement, no 2px 8px padding, no layer-2 background, and it shifts layout.
3. **BSP-003 major/new — GPUI u145b bottom status geometry/color wrong.** `view.rs:719-741` uses `.px(24)` and tertiary text rather than oracle padding 4px/right 120px and secondary truncated text.

Small exact excerpts are under `excerpts/`; machine-readable comparison is `static-source-comparison.json`.

## Clone runtime status

The exact `dsh web --no-open` binary did start and print a tokenized URL, and `dsh host ready` appeared. However repeated requests to that URL returned **404 Not Found** even after readiness (`logs/clone-web-404-probe.log`); Playwright consequently failed with `net::ERR_HTTP_RESPONSE_CODE_FAILURE` (`logs/clone-measure.stderr.log`). No Browser/WebUI clone DOM or paired clone screenshot could be captured. This is treated as a runtime payload/serving blocker, not as a pill-geometry defect. It does not weaken BSP-001, which is a direct exact-source absence.

## Pass/fail matrix

| Surface | Check | Result |
| --- | --- | --- |
| Oracle WebUI | 300 ms transition | reference pass: hidden through 297 ms, visible by 356 ms |
| Oracle WebUI | floating placement/geometry | reference pass: absolute, right 16, bottom 8, 68×22, padding 2px 8px |
| Rust Leptos WebUI | loading pill existence/transition | **fail BSP-001** |
| Rust Leptos WebUI | runtime DOM screenshot | **blocked**: exact-binary URL 404 |
| Rust Leptos WebUI | truncated/error shared CSS | pass static, runtime unverified: `.dp-status,.dp-error` copies oracle values |
| Rust GPUI u145b | 300 ms timing | pass static |
| Rust GPUI u145b | loading placement/geometry | **fail BSP-002** |
| Rust GPUI u145b | truncated/error rows | **fail BSP-003** |

fleet45 overlap: no fleet45 artifact mentioned directory-browser/loading pill coverage, so all three defects are classified **new** relative to fleet45 rather than fixed/stale/residual.
