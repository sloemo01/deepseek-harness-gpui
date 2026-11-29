# stop-render-oracle-residual validation evidence

- Lane: `stop-render-oracle-residual`
- Candidate: `4265dcaee0524760e053106a80a1dab890e3831f` (`git cat-file -t` = commit)
- Oracle: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` (`/Users/devin/repos/deepseek-harness` HEAD at validation; relevant oracle files clean: `True`)
- Validated at: `2026-11-29T13:49:16.663956Z`
- Status: **FAIL**, static-only, 6 residual defects
- Runtime manifest: `2026-11-29T13:44:49.602918+00:00`, exact candidate `True`; both binary SHA-256/size checks passed. No process launched; runtime lock not acquired. See `result.json.binary.reason_not_launched`.

## Pass/fail matrix

| Check | Result | Oracle ref | Candidate ref | Fleet overlap |
|---|---|---|---|---|
| Exact square stop SVG rect x3/y3/w10/h10/rx3 in both stop seats | FAIL | `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:558-560,577-579` | `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:1110,1117; rust/crates/ui-prelude/src/generated/icons.rs:337-341,785-789` | residual |
| primaryStops derivation | PASS | `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:376` | `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:175` | still passing |
| interruptible independent-stop derivation | PASS | `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:383` | `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:192-193` | still passing |
| Stop/Send hidden when session access excludes cancel/prompt | FAIL | `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:63-65,548,564; packages/client/ui-conversation/tests/input-bar.client.spec.tsx:1419-1445` | `rust/apps/dsh-gpui/src/main.rs:18919-18920; rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:237-241,1101,1115` | residual |
| primaryDisabled stop availability | PASS-WITH-CAVEAT | `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:66,381-382; packages/client/ui-conversation/src/client/apply.ts:469-480,559` | `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:187-191` | same caveat: expression shape is equivalent only because facts are owner supplied; owner access projection is defective |
| Stop tooltip renders stopKeys keycaps and joined tooltip accessible name | FAIL | `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:59,549,565; packages/client/ui-conversation/src/client/apply.ts:286-295; packages/client/ui-primitives/src/Tooltip.tsx:217-224` | `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:520-535,654-704` | residual |
| Native button aria/keyboard semantics: focusable, Enter/Space activation, aria-label/aria-busy | FAIL | `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:550-556,566-574` | `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:654-704,1101-1157` | residual |
| Escape/Esc Esc stop shortcut is registered and reaches cancellation | FAIL | `packages/client/ui-conversation/src/client/apply.ts:286-295` | `rust/crates/client/ui-conversation/src/units/u121a/apply.rs:394-405; rust/crates/client/ui-conversation/src/units/u121c/mod.rs:1-5; rust/apps/dsh-gpui/src/main.rs:9564-9573,20696` | residual central regression; unchanged at 4265dcae |
| Mouse-down editor-focus preservation and click-to-Stop event | FAIL | `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:324-344,555,573` | `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:929-937,1101-1111,1146-1156` | residual central regression; unchanged at 4265dcae |

## Defects

### DEFECT-1-stop-glyph-geometry-inexact — residual
Both composer stop seats still render icon("stop-fill") artwork (an 11x11 rounded-square path spanning 2.5..13.5) instead of the oracle-exact 10x10 rect x3/y3/rx3. composer-stop-exact contains the exact SVG but has no production consumer.
- Oracle: `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:558-560,577-579`
- Candidate: `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:1110,1117; rust/crates/ui-prelude/src/generated/icons.rs:337-341,785-789`
- Reproduction: Open a running ordinary session in dsh-gpui and inspect either square stop glyph. Static embedded SVG source is decisive.

### DEFECT-2-session-access-denial-not-projected-to-composer — residual
The GPUI owner still hardcodes prompt_denied=false and cancel_denied=false at exact candidate 4265dcae. main.rs has no ClientAccessState/AccessSource or session/prompt/session/cancel access projection, so resource-scoped denials can never hide Send/Stop as required.
- Oracle: `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:63-65,548,564; packages/client/ui-conversation/tests/input-bar.client.spec.tsx:1419-1445`
- Candidate: `rust/apps/dsh-gpui/src/main.rs:18919-18920; rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:237-241,1101,1115`
- Reproduction: Open a shared/read-only running Session whose access snapshot excludes session/prompt and/or session/cancel. Oracle hides the corresponding control; candidate facts are always false, so controls remain visible.

### DEFECT-3-stop-tooltip-missing-stopkeys — residual
Both stop tooltips omit stopKeys keycaps (Esc Esc) and the joined tooltip accessible name. ComposerTooltip stores only one SharedString label and InputBarFacts has no stop-key field.
- Oracle: `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:59,549,565; packages/client/ui-conversation/src/client/apply.ts:286-295; packages/client/ui-primitives/src/Tooltip.tsx:217-224`
- Candidate: `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:520-535,654-704`
- Reproduction: Hover or focus a running composer Stop control. Oracle exposes Stop generating plus Esc Esc keycaps/joined tooltip name; candidate can render only the bare label.

### DEFECT-4-no-button-keyboard-or-aria-semantics — residual
Composer stop/primary controls remain click-only Stateful Divs with no focus handle, focus tracking, Enter/Space activation, aria-label, or aria-busy analogue; the hidden label div is not an accessible-name mechanism.
- Oracle: `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:550-556,566-574`
- Candidate: `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:654-704,1101-1157`
- Reproduction: Tab-navigate the composer and press Enter/Space on Stop/Send. Oracle native buttons are reachable/activatable and expose aria-label/aria-busy; candidate controls have no keyboard or accessibility-state path.

### DEFECT-5-escape-stop-shortcut-disconnected-central-regression — residual central regression
The candidate still has no ComposerInputEvent::Escape/InputBarEvent::Escape path and main.rs escape_key_down only closes drawer surfaces then stops propagation. fixed_stop_shortcut() exists but is never referenced; EscapeShortcut is in u121c/shortcut.rs yet u121c/mod.rs exports only contracts, so it is not reachable as a module. Therefore response.stop/Esc Esc is neither registered nor functionally routed.
- Oracle: `packages/client/ui-conversation/src/client/apply.ts:286-295`
- Candidate: `rust/crates/client/ui-conversation/src/units/u121a/apply.rs:394-405; rust/crates/client/ui-conversation/src/units/u121c/mod.rs:1-5; rust/apps/dsh-gpui/src/main.rs:9564-9573,20696`
- Reproduction: Focus the composer during a running turn and press Esc Esc within the stop interval. Oracle fixed input reaches cancellation; at candidate source there is no event path that can do so.

### DEFECT-6-stop-mousedown-focus-preservation-regressed — residual central regression
Child stop buttons still do not suppress propagation on mouse down. The composer card focuses the editor on any non-workspace-trigger left mouse down without the oracle closest-control/defaultPrevented exclusion, so Stop/Send presses do not implement the oracle keepFocus behavior.
- Oracle: `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:324-344,555,573`
- Candidate: `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:929-937,1101-1111,1146-1156`
- Reproduction: With text focused in a running composer, press Stop. Oracle preventDefault/keepFocus preserves draft focus and excludes controls from card focus grabbing; candidate card-level mouse-down focuses the editor and the child no longer stops propagation.

## Positive stop-state evidence

- primaryStops derivation mechanically matches oracle (input_bar.rs:175 vs InputBar.tsx:376)
- interruptible independent-stop derivation mechanically matches oracle (input_bar.rs:192-193 vs InputBar.tsx:383)
- show_primary boolean shape mirrors oracle, but owner facts are hardwired false
- click-to-InputBarEvent::Stop remains wired for both enabled stop seats
- oracle-aligned pure primary-branch tests remain present at input_bar.rs:1233-1246,1406-1429

## Mechanical primary-expression comparison

`primary-expression-comparison.json` records exact oracle/candidate expressions and token-level projection mappings. All four pure branch shapes (`primaryStops`, `interruptible`, `primaryDisabled`, `show_primary`) match after the declared owner-fact projection; this is not a runtime or owner-fact parity pass because `blocked`, retry availability, and access denials remain hardcoded/absent in the GPUI owner.

## Candidate freshness / delta note

- Byte-identical relevant candidate files since fleet56: `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs`, `rust/crates/ui-prelude/src/generated/icons.rs`, `rust/apps/dsh-gpui/src/main.rs`, `rust/crates/client/ui-conversation/src/units/u121a/apply.rs`, `rust/crates/client/ui-conversation/src/units/u121c/shortcut.rs`, `rust/crates/client/ui-conversation/src/units/u121c/mod.rs`, and `rust/crates/client/ui-shortcuts/src/units/u142c/fixed.rs`. The lane-relevant diff file is therefore empty.
- Because `input_bar.rs` and `main.rs` are byte-identical to the fleet56 candidate, the lane facts remain hardwired: `blocked: false` line 18902, `retry_available: false` line 18906, `prompt_denied: false` line 18919, `cancel_denied: false` line 18920; Escape still only closes drawer surfaces at lines 9564-9573.
- The post-fleet56 central changes listed for Web error layout, browser prompts, disclosures, oracle schemas, subagent descriptions, rooted paths, desktop pairing, sandbox approvals, and session-title projection do not alter any lane-decisive GPUI composer/stop file.
- The post-fleet56 standalone Web shortcut catalog does not repair GPUI stop routing: `response.stop` appears as a display row at `rust/crates/client/web/src/browser_app.rs:8639` and as a sort special case at `rust/crates/client/ui-shortcuts/src/units/u142c/mod.rs:59-63`, but exact production grep finds zero `response.stop`/`fixed_stop_shortcut`/`EscapeShortcut` references in `rust/apps/dsh-gpui` and no GPUI cancellation path.
- Additional primary-state observation: pure `derive_input_bar` primary logic matches the oracle expressions and has oracle-aligned unit tests, but owner projection still cannot represent shared/free access denial or retry availability; end-to-end primary-state parity remains narrower than the pure function.

## Artifact files

- `result.json`
- `static-analysis.json`
- `pass-fail-matrix.json`
- `primary-expression-comparison.json`
- `binary-verification.json`
- `candidate-static-excerpts.txt`
- `oracle-static-excerpts.txt`
- `relevant-diff-fleet56-to-candidate.txt`
- `commands.txt`
- `lane-commands.txt`
- `static_validate.py`
- `adapt_static_validate.py`
- `build-manifest-copy.json`
