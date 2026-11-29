# stop-render-oracle-residual validation evidence

- Lane: `stop-render-oracle-residual`
- Candidate: `973e20525b92dc7cd03d9f693c4dac30531dc9eb` (`git cat-file -t` = commit)
- Oracle: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` (`/Users/devin/repos/deepseek-harness` HEAD at validation)
- Validated at: `2026-11-29T12:21:49.750127Z`
- Status: **FAIL**, static-only, 6 residual defects
- Runtime manifest: `2026-11-29T12:16:25.255056+00:00`, exact candidate `True`; both binary SHA-256/size checks passed. No process launched; runtime lock not acquired. See `result.json.binary.reason_not_launched`.

## Pass/fail matrix

| Check | Result | Oracle ref | Candidate ref | Fleet overlap |
|---|---|---|---|---|
| Exact square stop SVG rect x3/y3/w10/h10/rx3 in both stop seats | FAIL | `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:558-560,577-579` | `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:1109,1116; rust/crates/ui-prelude/src/generated/icons.rs:337-341,785-789` | residual |
| primaryStops derivation | PASS | `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:376` | `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:175` | still passing |
| interruptible independent-stop derivation | PASS | `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:383` | `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:192-193` | still passing |
| Stop/Send hidden when session access excludes cancel/prompt | FAIL | `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:63-65,548,564; packages/client/ui-conversation/tests/input-bar.client.spec.tsx:1419-1445` | `rust/apps/dsh-gpui/src/main.rs:18914-18915; rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:237-241,1100,1114` | residual |
| primaryDisabled stop availability | PASS-WITH-CAVEAT | `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:66,381-382; packages/client/ui-conversation/src/client/apply.ts:469-480,559` | `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:187-191` | same caveat: expression shape is equivalent only because facts are owner supplied; owner access projection is defective |
| Stop tooltip renders stopKeys keycaps and joined tooltip accessible name | FAIL | `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:59,549,565; packages/client/ui-conversation/src/client/apply.ts:286-295; packages/client/ui-primitives/src/Tooltip.tsx:217-224` | `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:520-535,663-704` | residual |
| Native button aria/keyboard semantics: focusable, Enter/Space activation, aria-label/aria-busy | FAIL | `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:550-556,566-574` | `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:654-704,1100-1157` | residual |
| Escape/Esc Esc stop shortcut is registered and reaches cancellation | FAIL | `packages/client/ui-conversation/src/client/apply.ts:286-295` | `rust/crates/client/ui-conversation/src/units/u121a/apply.rs:394-405; rust/crates/client/ui-conversation/src/units/u121c/mod.rs:1-5; rust/apps/dsh-gpui/src/main.rs:9561-9570,20648` | residual central regression first identified at fleet53; unchanged at 973e2052 |
| Mouse-down editor-focus preservation and click-to-Stop event | FAIL | `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:324-344,555,573` | `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:928-937,1100-1111,1145-1156` | residual central regression first identified at fleet53; unchanged at 973e2052 |

## Defects

### DEFECT-1-stop-glyph-geometry-inexact — residual
Both composer stop seats still render icon("stop-fill") artwork (an 11x11 rounded-square path spanning 2.5..13.5) instead of the oracle-exact 10x10 rect x3/y3/rx3. composer-stop-exact contains the exact SVG but has no production consumer.
- Oracle: `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:558-560,577-579`
- Candidate: `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:1109,1116; rust/crates/ui-prelude/src/generated/icons.rs:337-341,785-789`
- Reproduction: Open a running ordinary session in dsh-gpui and inspect either square stop glyph. Static embedded SVG source is decisive.

### DEFECT-2-session-access-denial-not-projected-to-composer — residual
The GPUI owner still hardcodes prompt_denied=false and cancel_denied=false at exact candidate 973e2052. main.rs has no ClientAccessState/AccessSource or session/prompt/session/cancel access projection, so resource-scoped denials can never hide Send/Stop as required.
- Oracle: `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:63-65,548,564; packages/client/ui-conversation/tests/input-bar.client.spec.tsx:1419-1445`
- Candidate: `rust/apps/dsh-gpui/src/main.rs:18914-18915; rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:237-241,1100,1114`
- Reproduction: Open a shared/read-only running Session whose access snapshot excludes session/prompt and/or session/cancel. Oracle hides the corresponding control; candidate facts are always false, so controls remain visible.

### DEFECT-3-stop-tooltip-missing-stopkeys — residual
Both stop tooltips omit stopKeys keycaps (Esc Esc) and the joined tooltip accessible name. ComposerTooltip stores only one SharedString label and InputBarFacts has no stop-key field.
- Oracle: `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:59,549,565; packages/client/ui-conversation/src/client/apply.ts:286-295; packages/client/ui-primitives/src/Tooltip.tsx:217-224`
- Candidate: `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:520-535,663-704`
- Reproduction: Hover or focus a running composer Stop control. Oracle exposes Stop generating plus Esc Esc keycaps/joined tooltip name; candidate can render only the bare label.

### DEFECT-4-no-button-keyboard-or-aria-semantics — residual
Composer stop/primary controls remain click-only Stateful Divs with no focus handle, focus tracking, Enter/Space activation, aria-label, or aria-busy analogue; the hidden label div is not an accessible-name mechanism.
- Oracle: `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:550-556,566-574`
- Candidate: `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:654-704,1100-1157`
- Reproduction: Tab-navigate the composer and press Enter/Space on Stop/Send. Oracle native buttons are reachable/activatable and expose aria-label/aria-busy; candidate controls have no keyboard or accessibility-state path.

### DEFECT-5-escape-stop-shortcut-disconnected-central-regression — residual central regression
The candidate still has no ComposerInputEvent::Escape/InputBarEvent::Escape path and main.rs escape_key_down only closes drawer surfaces then stops propagation. fixed_stop_shortcut() exists but is never referenced; EscapeShortcut is in u121c/shortcut.rs yet u121c/mod.rs exports only contracts, so it is not reachable as a module. Therefore response.stop/Esc Esc is neither registered nor functionally routed.
- Oracle: `packages/client/ui-conversation/src/client/apply.ts:286-295`
- Candidate: `rust/crates/client/ui-conversation/src/units/u121a/apply.rs:394-405; rust/crates/client/ui-conversation/src/units/u121c/mod.rs:1-5; rust/apps/dsh-gpui/src/main.rs:9561-9570,20648`
- Reproduction: Focus the composer during a running turn and press Esc Esc within the stop interval. Oracle fixed input reaches cancellation; at candidate source there is no event path that can do so.

### DEFECT-6-stop-mousedown-focus-preservation-regressed — residual central regression
Child stop buttons still do not suppress propagation on mouse down. The composer card focuses the editor on any non-workspace-trigger left mouse down without the oracle closest-control/defaultPrevented exclusion, so Stop/Send presses do not implement the oracle keepFocus behavior.
- Oracle: `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:324-344,555,573`
- Candidate: `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:928-937,1100-1111,1145-1156`
- Reproduction: With text focused in a running composer, press Stop. Oracle preventDefault/keepFocus preserves draft focus and excludes controls from card focus grabbing; candidate card-level mouse-down focuses the editor and the child no longer stops propagation.

## Positive stop-state evidence

- primaryStops derivation mechanically matches oracle (input_bar.rs:175 vs InputBar.tsx:376)
- interruptible independent-stop derivation mechanically matches oracle (input_bar.rs:192-193 vs InputBar.tsx:383)
- show_primary boolean shape mirrors oracle, but owner facts are hardwired false
- click-to-InputBarEvent::Stop remains wired for both enabled stop seats

## Candidate freshness / delta note

- Byte-identical relevant candidate files since fleet54: `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs`, `rust/crates/ui-prelude/src/generated/icons.rs`, `rust/crates/client/ui-conversation/src/units/u121a/apply.rs`, `rust/crates/client/ui-conversation/src/units/u121c/shortcut.rs`, `rust/crates/client/ui-conversation/src/units/u121c/mod.rs`, `rust/crates/client/ui-shortcuts/src/units/u142c/fixed.rs`
- Changed since fleet54: `rust/apps/dsh-gpui/src/main.rs`. The main.rs change did not repair the lane facts: prompt/cancel are still hardcoded false at lines 18914-18915 and Escape still only closes drawer surfaces at lines 9561-9570.
- Additional primary-state observation: Outside the stop-specific pass/fail rows, owner facts still hardcode blocked=false and retry_available=false; main.rs:13541-13544 explicitly says RetryContinuation is unreachable. This does not change the inherited stop-defect count but means end-to-end primary-state parity is narrower than the pure derive_input_bar expression.

## Artifact files

- `result.json`: complete machine-readable result, binary verification, facts, defects, matrix
- `static-analysis.json`: exact grep/line/hash facts
- `pass-fail-matrix.json`: matrix only
- `candidate-static-excerpts.txt` / `oracle-static-excerpts.txt`: exact numbered source excerpts
- `commands.txt`: exact logical commands used
- `build-manifest-copy.json`: small runtime manifest copy (no binaries copied)
