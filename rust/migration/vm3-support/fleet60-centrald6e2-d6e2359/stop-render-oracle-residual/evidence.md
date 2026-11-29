# stop-render-oracle-residual — exact candidate validation

- lane: `stop-render-oracle-residual`
- candidate/central commit: `d6e23593aa48c69ef4e823a842eaddb61d2ad200`
- fleet58 baseline commit used only as prior evidence: `725e33f29b3c3e336fa9aade145c7de68d95701b`; it is an ancestor of the candidate
- TypeScript oracle commit: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`; relevant oracle files were clean in the oracle checkout
- validated at: `2026-11-29T15:35:03.487612Z`
- verdict: **FAIL**, 6 residual defects

## Runtime freshness / serialization

`/Users/devin/dsh-fleet60-runtime/build-manifest.json` is exact for candidate `d6e23593aa48c69ef4e823a842eaddb61d2ad200`, built at `2026-11-29T15:20:18.665153+00:00` with exit 0. Both binary SHA-256 values and sizes match the manifest (`binary-verification.json`); filesystem mtimes are 10–11 minutes older than the manifest's copy timestamps, consistent with its note that d6e23593 was docs-only and code artifacts were unchanged, but recorded as a freshness caveat. No `dsh`/`dsh-gpui` process was launched: `/tmp/dsh60-runtime-lock` was occupied first by `stop-click-cancel-residual` and later by `commands-compact-export-feedback-residual`; the lock was not stolen. Launch time and screenshot time are null. Static exact-source/oracle comparison is decisive here: runtime cannot transform embedded `stop-fill` SVG into `composer-stop-exact`, add shortcut keycaps to a one-field tooltip, synthesize focus/ARIA/key handlers absent from control construction, project hardcoded owner/access facts, or connect unreferenced Escape stop code.

## Pass/fail matrix

| Check | Result | Oracle evidence | Candidate evidence | fleet overlap |
|---|---|---|---|---|
| Exact square stop SVG rect x3/y3/w10/h10/rx3 in both stop seats | FAIL | `InputBar.tsx:558-560,577-579` | `input_bar.rs:1110,1117 uses stop-fill; generated/icons.rs:337-341 vs exact asset at 785-789` | residual |
| primaryStops derivation | PASS-WITH-INTEGRATION-CAVEAT | `InputBar.tsx:376` | `input_bar.rs:175 exact pure expression; owner still hardcodes blocked:false at main.rs:19149` | still passing pure logic |
| interruptible independent-stop derivation | PASS | `InputBar.tsx:383` | `input_bar.rs:192-193` | still passing |
| Stop/Send hidden when session access excludes cancel/prompt | FAIL | `InputBar.tsx:63-65,548,564; tests:1419-1445` | `main.rs:19166-19167 hardcodes prompt/cancel denial false; input_bar.rs:237-241 consumes facts` | residual |
| primaryDisabled stop availability | PASS-WITH-CAVEAT | `InputBar.tsx:66,381-382; apply.ts:262-266` | `input_bar.rs:187-191; pointer Stop reaches cancel at main.rs:5133,13604-13618; caveat owner access projection defective` | same caveat |
| Stop tooltip renders stopKeys keycaps and joined accessible name | FAIL | `InputBar.tsx:59,549,565; apply.ts:286-295; Tooltip.tsx:217-224` | `input_bar.rs:520-535,654-704 bare one-string tooltip; no stop-key fact` | residual |
| Native button aria/keyboard semantics: focusable, Enter/Space activation, aria-label/aria-busy | FAIL | `InputBar.tsx:550-556,566-574` | `input_bar.rs:654-704,1101-1157 Stateful<Div> pointer-only controls` | residual |
| Escape/Esc Esc stop shortcut is registered and reaches cancellation | FAIL | `apply.ts:286-295` | `u121a/apply.rs:394-405 orphaned; u121c/mod.rs:1-5; shortcuts.rs:249-267 plus ui-shortcuts/fixed.rs:27-52 register menus only; main.rs:9623-9632 closes drawers` | residual central regression |
| Mouse-down editor-focus preservation and click-to-Stop event | FAIL | `InputBar.tsx:324-344,555,573` | `input_bar.rs:929-937 focuses editor for card mouse-down without control exclusion; buttons attach click only at 1111/1156` | residual central regression |


Machine-readable matrix: `pass-fail-matrix.json`. Mechanical branch comparison: `primary-expression-comparison.json`.

## Defects

### DEFECT-1-stop-glyph-geometry-inexact — residual

Both composer stop seats render `icon("stop-fill")` (`input_bar.rs:1110,1117`). The embedded `stop-fill` artwork is a rounded-square path spanning x/y 2.5 through 13.5 (`generated/icons.rs:337-341`), not the oracle's exact `<rect x="3" y="3" width="10" height="10" rx="3" fill="currentColor"/>` (`InputBar.tsx:558-560,577-579`). The correct asset exists as `composer-stop-exact` (`generated/icons.rs:785-789`) but exact-candidate composer source has zero references to it.

Reproduction: open a running ordinary session in `dsh-gpui` and inspect either stop glyph; compare the shape with the Web oracle. Static embedded SVG source is decisive.

### DEFECT-2-session-access-and-owner-block-facts-not-projected — residual

The oracle reads `session/prompt`, `session/cancel`, and `fileUploads/upload` access and hides rather than merely disables denied controls (`InputBar.tsx:63-65`, hide branches at 548/564); oracle tests define both access denial and blocked-running behavior (`input-bar.client.spec.tsx:1397-1445`). At exact candidate, the GPUI owner still hardcodes `blocked: false`, `prompt_denied: false`, and `cancel_denied: false` (`main.rs:19149,19166-19167`). Post-fleet58 access work is visible for workspace/session rows (`main.rs:2162-2230`) but those maps cover row operations such as rename/fork/archive and do not feed composer `session/prompt` or `session/cancel` facts. Thus shared/free/viewer denial or an owner block cannot produce oracle Stop/Send visibility/state.

Reproduction: open a shared/read-only running Session whose access snapshot excludes `session/prompt` and/or `session/cancel`, or a composer-blocked running session with a retained draft. Oracle hides denied controls or keeps Stop over the retained draft; candidate owner facts are fixed false, so the controls/state cannot follow.

### DEFECT-3-stop-tooltip-missing-stopkeys — residual

Oracle stop tooltips pass `shortcutKeys={stopKeys}` for both independent and primary stop (`InputBar.tsx:549,565`), while `apply.ts:286-295` publishes `['Esc','Esc']`; the Tooltip joins label plus keycaps into its accessible name (`Tooltip.tsx:217-224`). Candidate `ComposerTooltip` stores exactly one `SharedString` label (`input_bar.rs:520-535`), `InputBarFacts` has no stop-key field, and `circular_button` passes only that bare label (`input_bar.rs:654-704`).

Reproduction: hover or keyboard-focus a running composer Stop control. Oracle exposes `Stop generating Esc Esc`; candidate can render only `Stop generating`.

### DEFECT-4-no-button-keyboard-or-aria-semantics — residual

Oracle uses native `<button type="button">` with `aria-label`, `aria-busy` on the primary button, native disabled state, and implicit focus/Enter/Space activation (`InputBar.tsx:550-556,566-574`). Candidate controls are `Stateful<Div>` values built by `circular_button` (`input_bar.rs:654-704`) with pointer click handlers at 1111/1156 but no focus handle, focus tracking, tab stop, Enter/Space key handler, `aria-label`, or `aria-busy` analogue. The hidden label div at line 703 is not an accessibility contract.

Reproduction: tab-navigate the composer and press Enter/Space on Stop/Send. Oracle native buttons are reachable/activatable and expose label/busy state; candidate controls have no keyboard or accessibility-state path.

### DEFECT-5-escape-stop-shortcut-disconnected-central-regression — residual central regression

Oracle registers fixed `response.stop` as Esc Esc and installs the stop shortcut (`apply.ts:286-295`). Candidate has a `fixed_stop_shortcut()` definition (`u121a/apply.rs:394-405`) and a `StopSequence`/`EscapeShortcut` implementation (`u121c/shortcut.rs:75-125`), but `u121c/mod.rs:1-5` exports only contracts, production exact grep finds no `EscapeShortcut` integration and no `response.stop` in `rust/apps/dsh-gpui`, and the only `fixed_stop_shortcut` hit is its definition. The actual shortcut registry loops over `ui::fixed_commands` (`shortcuts.rs:249-267`), which are only move/select/dismiss menu reservations (`ui-shortcuts/fixed.rs:27-52`). `main.rs:9623-9632` merely closes drawer surfaces on Escape and stops propagation; root registration is at `main.rs:20950`.

Reproduction: focus the composer during a running turn and press Esc Esc within the stop interval. Oracle reaches cancellation; candidate source contains no event path that can do so.

### DEFECT-6-stop-mousedown-focus-preservation-regressed — residual central regression

Oracle button `onMouseDown={keepFocus}` prevents focus theft (`InputBar.tsx:324-344,555,573`) and the card's mouse-down path explicitly excludes nested controls. Candidate `circular_button` has no mouse-down/focus preservation path, while the composer card focuses the editor on any non-workspace-trigger left mouse down (`input_bar.rs:929-937`) without the oracle's closest-control/defaultPrevented exclusion. Stop/Send attach only click handlers (`input_bar.rs:1111,1156`).

Reproduction: with text focused in a running composer, press Stop. Oracle preserves draft focus/selection; candidate's event/focus path does not implement the oracle contract.

## Positive stop-state evidence

- Pure `primaryStops` mechanically matches oracle (`input_bar.rs:175` vs `InputBar.tsx:376`), with the owner-fact caveat above.
- Pure `interruptible` mechanically matches oracle (`input_bar.rs:192-193` vs `InputBar.tsx:383`).
- Pure hide/show expression shape mirrors oracle (`input_bar.rs:237-241` vs `InputBar.tsx:564`), but owner denial facts are hardwired false.
- Click-to-`InputBarEvent::Stop` remains wired for enabled stop seats (`input_bar.rs:641,1111`; `main.rs:5133,13604-13618`).
- `primarySubmitMode` shares the oracle plain Enter/click semantics: `false` in Rust corresponds to oracle `'enter'` rather than the accelerated chord (`input_bar.rs:194-195`; `submission-policy.ts:30-39`).

## Candidate freshness / delta from fleet58

Lane-decisive files are byte-identical to fleet58 except `rust/apps/dsh-gpui/src/main.rs`: blob comparison is in `static-analysis.json`. `input_bar.rs`, `generated/icons.rs`, `u121a/apply.rs`, `u121c/shortcut.rs`, `u121c/mod.rs`, `dsh-gpui/shortcuts.rs`, and `ui-shortcuts/fixed.rs` are unchanged. `main.rs` changed (+172/-29) almost entirely for Browser storage/workspace ownership; the lane keyword scan and full diff (`relevant-diff-fleet58-to-candidate.txt`) contain no stop/access/Escape/input-facts hunks. Current exact lines still hardcode `blocked:false`, `retry_available:false`, `prompt_denied:false`, and `cancel_denied:false` at 19149, 19153, 19166, and 19167. Therefore fleet58 conclusions were revalidated rather than copied; no lane defect is fixed at d6e23593.

## Artifact files

- `result.json`
- `static-analysis.json`
- `pass-fail-matrix.json`
- `primary-expression-comparison.json`
- `binary-verification.json`
- `candidate-static-excerpts.txt`
- `oracle-static-excerpts.txt`
- `relevant-diff-fleet58-to-candidate.txt`
- `commands.txt`
- `build-manifest-copy.json`
- `artifact-hashes.json`
- `collect.py` (read-only evidence collector used for exact excerpts/JSON)
- `lane-structured-output.json`
