# Lane stop-render-oracle-residual — fleet53 central6839 candidate evidence

- Exact candidate: `6839679c8d6163bd9a392e397c242a1b385b661f` (read through `git show`; no branch switch or product edit)
- TypeScript oracle: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` at `/Users/devin/repos/deepseek-harness` (read through `git show`)
- Validation generated: `2026-11-29T11:05:40.001706Z`; mode: static-only
- Manifest: `/Users/devin/dsh-fleet53-runtime/build-manifest.json`, candidate `6839679c8d6163bd9a392e397c242a1b385b661f`, built at `2026-11-29T10:56:56.692688+00:00`
- `dsh` sha256 match: `True`, actual `b06e368e04e2e64e4351f9ea6e896b88f313a2f6879094b38110c1dd4d0565f0`, size `59119360`, mtime UTC `2026-11-29T10:54:18.657258Z`
- `dsh-gpui` sha256 match: `True`, actual `c3c075d364cab869c00136c19ef4ed458cbb342a5497bd5d2f155cbcc23c8bed`, size `59335328`, mtime UTC `2026-11-29T10:54:23.669969Z`
- Binary launch time: none; screenshot time: none; runtime lock: not acquired. Static source is decisive for all checks; no GUI process was launched.

## Pass/fail matrix

| Check | Oracle reference | Candidate reference | Result | fleet45/48 overlap |
|---|---|---|---|---|
| Exact square stop SVG rect x3/y3/w10/h10/rx3 in both stop seats | `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:558-560,577-579` | `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:1109,1116; rust/crates/ui-prelude/src/generated/icons.rs:337-341,785-789` | **FAIL** | residual |
| primaryStops derivation | `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:376` | `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:175` | **PASS** | still passing |
| interruptible independent-stop derivation | `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:383` | `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:192-193` | **PASS** | still passing |
| Stop/Send hidden when session access excludes cancel/prompt | `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:63-65,548,564; packages/client/ui-conversation/tests/input-bar.client.spec.tsx:1419-1445` | `rust/apps/dsh-gpui/src/main.rs:19076-19078; rust/crates/api/remote-access/src/units/u009a/mod.rs:556-561; rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:237-241,1100,1114` | **FAIL** | residual, with integration now absent entirely rather than upload-only |
| primaryDisabled stop availability | `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:66,381-382; packages/client/ui-conversation/src/client/apply.ts:469-480,559` | `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:187-191` | **PASS-WITH-CAVEAT** | same caveat: expression shape is equivalent only because facts are owner supplied; owner access projection is defective |
| Stop tooltip renders stopKeys keycaps and joined tooltip accessible name | `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:59,549,565; packages/client/ui-conversation/src/client/apply.ts:286-295; packages/client/ui-primitives/src/Tooltip.tsx:217-224` | `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:520-535,663-704` | **FAIL** | residual |
| Native button aria/keyboard semantics: focusable, Enter/Space activation, aria-label/aria-busy | `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:550-556,566-574` | `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:654-704,1100-1157` | **FAIL** | residual |
| Escape/Esc Esc stop shortcut is registered and reaches cancellation | `packages/client/ui-conversation/src/client/apply.ts:286-295` | `rust/crates/client/ui-conversation/src/units/u121a/apply.rs:394-405; rust/crates/client/ui-conversation/src/units/u121c/mod.rs:1-5; rust/apps/dsh-gpui/src/main.rs:9727-9736` | **FAIL** | new central regression: fleet48 forwarded ComposerInputEvent::Escape into stop-sequence handling; candidate has no Escape event variant/handler and the u121c shortcut implementation is not even exported |
| Mouse-down editor-focus preservation and click-to-Stop event | `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:324-344,555,573` | `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:928-937,1100-1111,1145-1156` | **FAIL** | new central regression: fleet45/fleet48 passed; candidate removed child on_mouse_down propagation suppression while the card focuses the editor on any non-workspace-trigger mouse down |

## Defects and reproduction

### DEFECT-1-stop-glyph-geometry-inexact — residual
Both composer stop seats still render icon("stop-fill") artwork (an 11x11 rounded-square path spanning 2.5..13.5) instead of the oracle-exact 10x10 rect x3/y3/rx3. composer-stop-exact contains the exact SVG but has no production consumer.

- Oracle: `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:558-560,577-579`
- Candidate: `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:1109,1116; rust/crates/ui-prelude/src/generated/icons.rs:337-341,785-789`
- Reproduction: Open a running ordinary session in dsh-gpui and inspect either square stop glyph. Static embedded SVG source is decisive.

### DEFECT-2-session-access-denial-not-projected-to-composer — residual
The GPUI owner hardcodes prompt_denied=false and cancel_denied=false. No ClientAccessState/AccessSource/fileUploads upload/session access projection appears in main.rs, so resource-scoped session/prompt and session/cancel denials can never hide Send/Stop as required.

- Oracle: `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:63-65,548,564; packages/client/ui-conversation/tests/input-bar.client.spec.tsx:1419-1445`
- Candidate: `rust/apps/dsh-gpui/src/main.rs:19076-19078; rust/crates/api/remote-access/src/units/u009a/mod.rs:556-561; rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:237-241,1100,1114`
- Reproduction: Open a shared/read-only running Session whose access snapshot excludes session/prompt and/or session/cancel. Oracle hides the corresponding control; candidate facts are always false, so controls remain visible.

### DEFECT-3-stop-tooltip-missing-stopkeys — residual
Both stop tooltips omit stopKeys keycaps (Esc Esc) and the joined tooltip accessible name. ComposerTooltip stores only one SharedString label and no InputBarFacts stop-key field exists.

- Oracle: `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:59,549,565; packages/client/ui-conversation/src/client/apply.ts:286-295; packages/client/ui-primitives/src/Tooltip.tsx:217-224`
- Candidate: `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:520-535,663-704`
- Reproduction: Hover or focus a running composer Stop control. Oracle exposes Stop generating plus Esc Esc keycaps/joined tooltip name; candidate can render only the bare label.

### DEFECT-4-no-button-keyboard-or-aria-semantics — residual
Composer stop/primary controls remain click-only Stateful Divs with no focus handle, focus tracking, Enter/Space activation, aria-label, or aria-busy analogue; the hidden label div is not an accessible-name mechanism.

- Oracle: `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:550-556,566-574`
- Candidate: `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:654-704,1100-1157`
- Reproduction: Tab-navigate the composer and press Enter/Space on Stop/Send. Oracle native buttons are reachable/activatable and expose aria-label/aria-busy; candidate controls have no keyboard or accessibility-state path.

### DEFECT-5-escape-stop-shortcut-disconnected-central-regression — new central regression
The candidate has no ComposerInputEvent::Escape/InputBarEvent::Escape path and main.rs escape_key_down only closes drawer surfaces. fixed_stop_shortcut() exists but is never referenced; the newer EscapeShortcut implementation is in u121c/shortcut.rs yet u121c/mod.rs exports only contracts, so it is not even reachable as a module. Therefore response.stop/Esc Esc is neither registered nor functionally routed.

- Oracle: `packages/client/ui-conversation/src/client/apply.ts:286-295`
- Candidate: `rust/crates/client/ui-conversation/src/units/u121a/apply.rs:394-405; rust/crates/client/ui-conversation/src/units/u121c/mod.rs:1-5; rust/crates/client/ui-conversation/src/units/u121c/shortcut.rs:75-132; rust/apps/dsh-gpui/src/main.rs:9727-9736`
- Reproduction: Focus the composer during a running turn and press Esc Esc within the stop interval. Oracle fixed input reaches cancellation; at candidate source there is no event path that can do so.

### DEFECT-6-stop-mousedown-focus-preservation-regressed — new central regression
fleet45/fleet48 child stop buttons suppressed propagation on mouse down; candidate removed those handlers. The composer card still focuses the editor on any non-workspace-trigger left mouse down without the oracle's closest-control/defaultPrevented exclusion, so Stop/Send presses no longer implement the oracle keepFocus behavior.

- Oracle: `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:324-344,555,573`
- Candidate: `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:928-937,1100-1111,1145-1156`
- Reproduction: With text focused in a running composer, press Stop. Oracle preventDefault/keepFocus preserves draft focus and excludes controls from card focus grabbing; candidate card-level mouse-down focuses the editor and the child no longer stops propagation.

## Mechanical negative evidence

- `composer_stop_exact_consumers`: count `0` — zero means no production consumer anywhere under rust/; exact grep stdout is in `static-analysis.json`.
- `fixed_stop_shortcut_references`: count `1` — the single hit is the definition itself; there are zero call sites; exact grep stdout is in `static-analysis.json`.
- `escape_shortcut_references`: count `3` — all hits are the struct/impl/test inside the unexported u121c/shortcut.rs file; there are zero app or exported-module integration hits; exact grep stdout is in `static-analysis.json`.
- `input_escape_event_references`: count `0` — zero means no composer Escape event variant or owner handling remains; exact grep stdout is in `static-analysis.json`.
- `main_access_projection`: count `0` — zero means main.rs has no ClientAccessState/AccessSource/fileUploads/session-access projection at all; exact grep stdout is in `static-analysis.json`.

## Artifact index
- `result.json` — machine-readable verdict, defects, matrix, binary verification
- `static-analysis.json` — exact grep/string facts and blob hashes
- `pass-fail-matrix.json` — matrix alone
- `candidate-static-excerpts.txt` / `oracle-static-excerpts.txt` — numbered exact source excerpts
- `binary-verification.json` / `build-manifest-copy.json` — runtime freshness evidence
- `commands.txt` / `commands.json` — read-only commands used
- `validate_static.py` — generator for this evidence
