# stop-render-oracle-residual — exact candidate validation

- lane: `stop-render-oracle-residual`
- candidate/central commit: `725e33f29b3c3e336fa9aade145c7de68d95701b`
- fleet57 baseline commit used only as prior evidence: `4265dcaee0524760e053106a80a1dab890e3831f`
- TypeScript oracle commit: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`; relevant oracle files were clean in the oracle checkout
- validated at: `2026-11-29T14:34:44.352152Z`
- verdict: **FAIL**, 6 residual defects

## Runtime freshness / serialization

`/Users/devin/dsh-fleet58-runtime/build-manifest.json` is exact for candidate `725e33f29b3c3e336fa9aade145c7de68d95701b`, built at `2026-11-29T14:26:27.184922+00:00` with exit 0. Both binary SHA-256 values and sizes match the manifest (`binary-verification.json`). No `dsh`/`dsh-gpui` process was launched, so launch time and screenshot time are null. The shared mkdir lock was observed occupied by another fleet58 lane and was not stolen. Static validation is decisive here: runtime cannot transform the embedded `stop-fill` SVG into `composer-stop-exact`, add shortcut keycaps to a one-field tooltip, synthesize focus/ARIA/key handlers absent from the control construction, project access facts hardcoded false, or connect unreferenced Escape stop code.

## Pass/fail matrix

| Check | Result | Oracle evidence | Candidate evidence | fleet overlap |
|---|---|---|---|---|
| Exact square stop SVG rect x3/y3/w10/h10/rx3 in both stop seats | FAIL | `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:558-560,577-579` | `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:1110,1117`; `rust/crates/ui-prelude/src/generated/icons.rs:337-341,785-789` | residual |
| primaryStops derivation | PASS | `InputBar.tsx:376` | `input_bar.rs:175` | still passing |
| interruptible independent-stop derivation | PASS | `InputBar.tsx:383` | `input_bar.rs:192-193` | still passing |
| Stop/Send hidden when session access excludes cancel/prompt | FAIL | `InputBar.tsx:63-65,548,564`; `packages/client/ui-conversation/tests/input-bar.client.spec.tsx:1419-1445` | `rust/apps/dsh-gpui/src/main.rs:19117-19118`; `input_bar.rs:237-241,1101,1115` | residual |
| primaryDisabled stop availability | PASS-WITH-CAVEAT | `InputBar.tsx:66,381-382`; `apply.ts:262-266,286-288` | `input_bar.rs:187-191` | same caveat; owner access projection defective |
| Stop tooltip renders stopKeys keycaps and joined tooltip accessible name | FAIL | `InputBar.tsx:59,549,565`; `apply.ts:286-295`; `packages/client/ui-primitives/src/Tooltip.tsx:217-224` | `input_bar.rs:520-535,654-704` | residual |
| Native button aria/keyboard semantics: focusable, Enter/Space activation, aria-label/aria-busy | FAIL | `InputBar.tsx:550-556,566-574` | `input_bar.rs:654-704,1101-1157` | residual |
| Escape/Esc Esc stop shortcut is registered and reaches cancellation | FAIL | `apply.ts:286-295` | `u121a/apply.rs:394-405`; `u121c/mod.rs:1-5`; `main.rs:9603-9612,20901` | residual central regression |
| Mouse-down editor-focus preservation and click-to-Stop event | FAIL | `InputBar.tsx:324-344,555,573` | `input_bar.rs:929-937,1101-1111,1146-1156` | residual central regression |

Machine-readable matrix: `pass-fail-matrix.json`. Mechanical branch comparison: `primary-expression-comparison.json`.

## Defects

### DEFECT-1-stop-glyph-geometry-inexact — residual

Both composer stop seats render `icon("stop-fill")` (`input_bar.rs:1110,1117`). The embedded `stop-fill` artwork is a rounded-square path spanning x/y 2.5 through 13.5 (`generated/icons.rs:337-341`), not the oracle's exact `<rect x="3" y="3" width="10" height="10" rx="3" fill="currentColor"/>` (`InputBar.tsx:558-560,577-579`). The correct asset exists as `composer-stop-exact` (`generated/icons.rs:785-789`) but exact-candidate `input_bar.rs` has zero references to it.

Reproduction: open a running ordinary session in `dsh-gpui` and inspect either stop glyph; compare the shape with the Web oracle. Static embedded SVG source is decisive.

### DEFECT-2-session-access-denial-not-projected-to-composer — residual

The oracle reads `session/prompt`, `session/cancel`, and `fileUploads/upload` access and hides rather than merely disables denied controls (`InputBar.tsx:63-65`, hide branches at 548/564). At exact candidate, the GPUI owner still hardcodes `prompt_denied: false` and `cancel_denied: false` (`main.rs:19117-19118`). Exact-source grep finds no `session/prompt` or `session/cancel` mentions in `main.rs`; the lane-relevant fleet57→candidate diff also has no permission/access hits. Thus shared/free or viewer-principal denial cannot hide Send/Stop in the native composer.

Reproduction: open a shared/read-only running Session whose access snapshot excludes `session/prompt` and/or `session/cancel`. Oracle hides the corresponding control; candidate owner facts are always false, so controls remain visible.

### DEFECT-3-stop-tooltip-missing-stopkeys — residual

Oracle stop tooltips pass `shortcutKeys={stopKeys}` for both independent and primary stop (`InputBar.tsx:549,565`), while `apply.ts:286-295` publishes `['Esc','Esc']`; the Tooltip joins label plus keycaps into its accessible name (`Tooltip.tsx:217-224`). Candidate `ComposerTooltip` stores exactly one `SharedString` label (`input_bar.rs:520-535`), `InputBarFacts` has no stop-key field, and `circular_button` passes only that bare label (`input_bar.rs:654-704`).

Reproduction: hover or keyboard-focus a running composer Stop control. Oracle exposes `Stop generating Esc Esc`; candidate can render only `Stop generating`.

### DEFECT-4-no-button-keyboard-or-aria-semantics — residual

Oracle uses native `<button type="button">` with `aria-label`, `aria-busy` on the primary button, native disabled state, and implicit focus/Enter/Space activation (`InputBar.tsx:550-556,566-574`). Candidate controls are `Stateful<Div>` values built by `circular_button` (`input_bar.rs:654-704`) with pointer click handlers at 1111/1156 but no focus handle, focus tracking, tab stop, Enter/Space key handler, `aria-label`, or `aria-busy` analogue. The hidden label div at line 703 is not an accessibility contract.

Reproduction: tab-navigate the composer and press Enter/Space on Stop/Send. Oracle native buttons are reachable/activatable and expose label/busy state; candidate controls have no keyboard or accessibility-state path.

### DEFECT-5-escape-stop-shortcut-disconnected-central-regression — residual central regression

Oracle registers fixed `response.stop` as Esc Esc and installs the stop shortcut (`apply.ts:286-295`). Candidate has a `fixed_stop_shortcut()` definition (`u121a/apply.rs:394-405`) and a `StopSequence`/`EscapeShortcut` implementation, but `u121c/mod.rs` exports only contracts, exact grep finds zero `EscapeShortcut` references in `rust/apps/dsh-gpui` or the module export, zero `response.stop` references in `rust/apps/dsh-gpui`, and the only `fixed_stop_shortcut` hit is the definition. `main.rs:9603-9612` merely closes drawer surfaces on Escape and stops propagation; root registration is at `main.rs:20901`.

Reproduction: focus the composer during a running turn and press Esc Esc within the stop interval. Oracle reaches cancellation; candidate source contains no event path that can do so.

### DEFECT-6-stop-mousedown-focus-preservation-regressed — residual central regression

Oracle button `onMouseDown={keepFocus}` prevents focus theft (`InputBar.tsx:324-344,555,573`) and the card's mouse-down path explicitly excludes nested controls. Candidate `circular_button` has no mouse-down/focus preservation path, while the composer card focuses the editor on any non-workspace-trigger left mouse down (`input_bar.rs:929-937`) without the oracle's closest-control/defaultPrevented exclusion. Stop/Send attach only click handlers (`input_bar.rs:1101-1111,1146-1156`).

Reproduction: with text focused in a running composer, press Stop. Oracle preserves draft focus/selection; candidate's event/focus path does not implement the oracle contract.

## Positive stop-state evidence

- Pure `primaryStops` mechanically matches oracle (`input_bar.rs:175` vs `InputBar.tsx:376`).
- Pure `interruptible` mechanically matches oracle (`input_bar.rs:192-193` vs `InputBar.tsx:383`).
- Pure hide/show expression shape mirrors oracle (`input_bar.rs:237-241` vs `InputBar.tsx:564`), but owner facts are hardwired false.
- Click-to-`InputBarEvent::Stop` remains wired for enabled stop seats (`input_bar.rs:641,1111`; `main.rs:5113,13584-13598`).
- Oracle-aligned pure primary-branch tests remain in `input_bar.rs:1233-1246,1406-1429`.

## Candidate freshness / delta from fleet57

Lane-decisive files are byte-identical to fleet57 except `rust/apps/dsh-gpui/src/main.rs`: blob comparison is in `static-analysis.json`. `input_bar.rs`, `generated/icons.rs`, `u121a/apply.rs`, `u121c/shortcut.rs`, `u121c/mod.rs`, and `ui-shortcuts/.../fixed.rs` are unchanged. `main.rs` changed (+261/-13) but the lane-relevant diff (`relevant-diff-fleet57-to-candidate.txt`) contains no stop/access/Escape changes; hardcoded `blocked:false`, `retry_available:false`, `prompt_denied:false`, and `cancel_denied:false` remain at current lines 19100, 19104, 19117, and 19118. Therefore fleet57 conclusions were revalidated rather than copied: five defects are byte-identical residual, and the owner-fact/Escape defects remain residual in the changed main.rs.

## Artifact files

- `result.json`
- `static-analysis.json`
- `pass-fail-matrix.json`
- `primary-expression-comparison.json`
- `binary-verification.json`
- `candidate-static-excerpts.txt`
- `oracle-static-excerpts.txt`
- `relevant-diff-fleet57-to-candidate.txt`
- `commands.txt`
- `build-manifest-copy.json`

- `artifact-hashes.json`
