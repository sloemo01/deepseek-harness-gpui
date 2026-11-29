# Lane stop-render-oracle-residual — fleet52 centralc9ff candidate evidence

- Exact candidate: `c9ff5b7565c004d124b2c523119c712b01256938` (`c9ff5b7565c004d124b2c523119c712b01256938 2026-11-29T01:55:39-08:00 Reuse shared Agent presets cards in the browser`)
- TypeScript oracle: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` at `/Users/devin/repos/deepseek-harness` (read-only through `git show 4b399c39a6d1479cd84ca591b4d7c88e24d38a96:path`)
- Validation started: `2026-11-29T10:04:57.171489Z`; completed: `2026-11-29T10:04:58.869965Z`
- Static source rule: candidate evidence came from `git show c9ff5b7565c004d124b2c523119c712b01256938:<path>`; the parent checkout was never switched and no product file was edited.
- Prior-evidence rule: fleet45-fleet51 conclusions were used only as comparison leads. `icons.rs` is byte-identical to fleet48, while `input_bar.rs` and `main.rs` changed; all nine lane-relevant blobs are byte-identical to fleet51 `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0`, but each check below was mechanically re-evaluated from exact c9ff5b75 source rather than copied.

## Runtime freshness and serialization

- Manifest: `/Users/devin/dsh-fleet52-runtime/build-manifest.json`, candidate `c9ff5b7565c004d124b2c523119c712b01256938`, built at `2026-11-29T09:59:45.796335+00:00`.
- `dsh` sha256 match: `True`; `dsh-gpui` sha256 match: `True`.
- Binary launch time: none. Screenshot time: none. Runtime lock: not acquired. Another lane owned `/tmp/dsh52-runtime-lock` when checked after the static pass; this lane did not steal or remove it. Reason: this lane's decisive questions are mechanically decidable from exact embedded SVG assets and branch/event source; no runtime state can transform `stop-fill` into `composer-stop-exact`, add a keys parameter to `ComposerTooltip`, add focus/key/ARIA handling absent from control construction, or create mouse-down handlers absent from control construction. No stale binary was used.

## Pass/fail matrix

| Check | Oracle reference | Candidate reference | Result | fleet45 overlap |
|---|---|---|---|---|
| Exact square stop SVG rect x3/y3/w10/h10/rx3 in both stop seats | `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:558-560,577-579` | `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:1109,1116; rust/crates/ui-prelude/src/generated/icons.rs:337-341,785-789` | **FAIL** | residual; exact asset still exists but both seats still consume stop-fill |
| primaryStops derivation | `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:376` | `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:175` | **PASS** | still passing as a pure derivation; owner fact projection remains defective below |
| interruptible independent-stop derivation | `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:383` | `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:192-193,1100` | **PASS** | still passing as a pure derivation |
| Stop/Send hidden when session access excludes cancel/prompt | `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:63-65,548,564; packages/client/ui-conversation/tests/input-bar.client.spec.tsx:1419-1445` | `rust/apps/dsh-gpui/src/main.rs:19059,19076-19078; rust/crates/api/remote-access/src/units/u009a/mod.rs:556-561; rust/apps/dsh-gpui/src/remote.rs:195-200,217-218` | **FAIL** | residual; surrounding upload-access wiring changed/regressed, but prompt/cancel facts remain hardcoded false and no session access lookup exists |
| primaryDisabled stop availability | `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:66,381-382; packages/client/ui-conversation/src/client/apply.ts:469-480,559` | `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:187-191,1145-1156` | **PASS-WITH-CAVEAT** | pure expression remains equivalent for visible Session-backed states, but cancel_denied is unreachable because the owner hardcodes it false |
| Stop tooltip renders stopKeys keycaps and joined tooltip name | `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:59,549,565; packages/client/ui-conversation/src/client/apply.ts:286-295; packages/client/ui-primitives/src/Tooltip.tsx:217-224; packages/client/ui-conversation/tests/input-bar.client.spec.tsx:1161-1178` | `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:520-535,663,699-702; rust/crates/client/ui-conversation/src/units/u121a/apply.rs:394-405; rust/apps/dsh-gpui/src/shortcuts.rs:238-267` | **FAIL** | residual; fixed stop spec exists in a platform-neutral unit but the composer tooltip has no keys input and GPUI fixed registration does not expose response.stop |
| Native button aria/keyboard semantics: focusable, Enter/Space activation, aria-label/aria-busy | `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:550-556,566-574; packages/client/ui-conversation/tests/input-bar.client.spec.tsx:822-828,1163-1174` | `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:654-703,1100-1111,1145-1156` | **FAIL** | residual; controls remain click-only Stateful Divs |
| Mouse-down editor-focus preservation and click-to-Stop event | `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:324-329,332-334,555,573` | `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:929-936,1100-1111,1145-1156` | **PASS-WITH-CAVEAT** | changed relative to fleet45/fleet48: explicit mouse-down suppression is absent at exact c9ff5b75, but the stop controls are non-focusable Stateful Divs and retain independent on_click handlers; not counted as a defect without runtime evidence of click loss |

## Defects and reproduction

### DEFECT-1-stop-glyph-geometry-inexact — residual
Both composer stop seats render icon("stop-fill") whose embedded artwork is an 11x11 rounded-square path spanning 2.5..13.5 with radius about 1, instead of the oracle-exact 10x10 rect x3/y3/rx3. The exact composer-stop-exact asset exists but has no input_bar consumer.

- Oracle: `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:558-560,577-579`
- Candidate: `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:1109,1116; rust/crates/ui-prelude/src/generated/icons.rs:337-341,785-789`
- fleet45 overlap: residual
- Reproduction: Open a running ordinary session in dsh-gpui and inspect either square stop glyph; compare against the React oracle. Static source is decisive because the SVG asset is embedded verbatim.

### DEFECT-2-session-access-denial-not-projected-to-composer — residual
The GPUI owner still hardcodes blocked=false, prompt_denied=false, and cancel_denied=false. main.rs contains no ClientAccessState use and no session/prompt or session/cancel access lookup; those endpoint names appear only as remote invocation methods in remote.rs. Therefore Stop is not withheld when session/cancel is excluded and Send is not withheld when session/prompt is excluded, contrary to the oracle contract and tests. Unlike fleet48, exact c9ff5b75 has no fileUploads/upload remote-access refresh at all, so the access projection is weaker than fleet48 even though the stop-specific defect is unchanged.

- Oracle: `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:63-65,548,564; packages/client/ui-conversation/tests/input-bar.client.spec.tsx:1419-1445`
- Candidate: `rust/apps/dsh-gpui/src/main.rs:19059,19076-19078; rust/crates/api/remote-access/src/units/u009a/mod.rs:556-561; rust/apps/dsh-gpui/src/remote.rs:195-200,217-218`
- fleet45 overlap: residual, with surrounding access wiring changed/regressed
- Reproduction: Open a shared/read-only running Session whose access snapshot excludes session/prompt and/or session/cancel. Oracle hides Send/Stop; candidate facts can never represent those denials, so the buttons remain visible.

### DEFECT-3-stop-tooltip-missing-stopkeys — residual
Both stop tooltips omit the registered stopKeys keycaps (Esc Esc) and the joined tooltip accessible name. ComposerTooltip accepts only one label SharedString, circular_button passes only that label, and the fixed response.stop spec in u121a is not wired into the GPUI composer tooltip.

- Oracle: `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:59,549,565; packages/client/ui-conversation/src/client/apply.ts:286-295; packages/client/ui-primitives/src/Tooltip.tsx:217-224; packages/client/ui-conversation/tests/input-bar.client.spec.tsx:1161-1178`
- Candidate: `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:520-535,663,699-702; rust/crates/client/ui-conversation/src/units/u121a/apply.rs:394-405; rust/apps/dsh-gpui/src/shortcuts.rs:238-267`
- fleet45 overlap: residual
- Reproduction: Hover or keyboard-focus a running composer Stop control. Oracle exposes "Stop generating Esc Esc" with two keycaps; candidate source can render only bare "Stop generating".

### DEFECT-4-no-button-keyboard-or-aria-semantics — residual
Composer stop/primary controls remain click-only Stateful Divs with no focus handle, focus tracking, Enter/Space key activation, aria-label, or aria-busy analogue; the hidden label div is not an accessible-name mechanism.

- Oracle: `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:550-556,566-574; packages/client/ui-conversation/tests/input-bar.client.spec.tsx:822-828,1163-1174`
- Candidate: `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:654-703,1100-1111,1145-1156`
- fleet45 overlap: residual
- Reproduction: Tab-navigate the composer and press Enter/Space on Stop/Send. Oracle native buttons are reachable/activatable and expose aria-label/aria-busy; candidate controls have no keyboard or accessibility-state path.

## c9ff5b75 access-wiring state

The diff-relevant mechanical facts are in `static-analysis.json`. fleet48 still had a `remote_access_state` upload-access refresh path in `main.rs`; exact c9ff5b75 `main.rs` contains no `ClientAccessState` reference and no `fileUploads/upload` lookup. That does not create the stop defect (prompt/cancel were already hardcoded), but it means older statements saying upload access is still refreshed are stale at this candidate.

## Changed mouse-down implementation caveat

fleet48 exact source (`fleet48-comparison-excerpts.txt`) had explicit left-mouse-down propagation suppression on stop-capable buttons; exact c9ff5b75 does not contain those handlers. This is not counted as a defect in this lane because the assigned stop controls are non-focusable Stateful Divs, they retain independent `on_click` handlers, and static source alone does not establish click loss. It remains scored `PASS-WITH-CAVEAT`, not proof of full mouse parity.

## Artifact index

- `result.json` — machine-readable verdict, defects, matrix, binary verification
- `structured-output.json` — lane structured-output payload
- `validation-run.log` — validation timestamps and runtime-lock/launch disposition
- `static-analysis.json` — mechanical grep/branch facts and blob hashes
- `pass-fail-matrix.json` — matrix alone
- `candidate-static-excerpts.txt` / `oracle-static-excerpts.txt` — numbered exact source excerpts
- `fleet48-comparison-excerpts.txt` — exact fleet48 mouse-down handler evidence used to classify the changed c9ff5b75 mouse-down implementation
- `binary-verification.json` / `build-manifest-copy.json` — runtime freshness evidence
- `commands.txt` — reproducible read-only commands
- `validate_static.py` — extraction/check generator used for this evidence
