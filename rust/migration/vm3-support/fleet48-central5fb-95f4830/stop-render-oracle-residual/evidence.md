# Lane stop-render-oracle-residual — fleet48 central5fb candidate evidence

- Exact candidate: `95f4830e7a686e3877023d3e25579d64674e42f2` (`95f4830e7a686e3877023d3e25579d64674e42f2 2026-11-28T23:30:18-08:00 Merge commit '5fbcc5e8b9079460c0a6d3521b2fbdad21741dfd' into vm3rem27/central7ee3-integration-validation`)
- fleet45 baseline candidate: `94dca89161d346718661593dcac0d0b06be36273` (`94dca89161d346718661593dcac0d0b06be36273 2026-11-28T21:51:08-08:00 Merge remote-tracking branch 'origin/gpui-rust-rewrite' into vm3rem27/central7ee3-integration-validation`)
- TypeScript oracle: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` at `/Users/devin/repos/deepseek-harness` (read-only)
- Validation started: `2026-11-29T07:48:30Z`; completed: `2026-11-29T07:48:31Z`
- Static source rule: candidate evidence came from `git show 95f4830e7a686e3877023d3e25579d64674e42f2:<path>`; the parent checkout was never switched and no product file was edited.
- fleet45 comparison: `input_bar.rs` blob identical=True, `icons.rs` blob identical=True, `remote_access` blob identical=True, `main.rs` blob identical=False. `main.rs` changed elsewhere, but the mechanical diff scan for access/stop/glyph terms produced no relevant hits: `[]`.
- Consequence: the central `5fbcc5e8` visual-parity work did **not** change the stop implementation under test; the input bar and generated icon blobs are exactly the fleet45 blobs.

## Runtime freshness and serialization

- Manifest: `/Users/devin/dsh-fleet48-runtime/build-manifest.json`, candidate `95f4830e7a686e3877023d3e25579d64674e42f2`, exact candidate match `True`, built at `2026-11-29T07:45:08.856644+00:00`.
- `dsh` sha256 match: `True`; `dsh-gpui` sha256 match: `True`.
- Binary launch time: none. Screenshot time: none. Runtime lock: not acquired because no dsh/dsh-gpui/app process was launched. Reason: this lane's questions are mechanically decidable from exact embedded SVG assets and branch/event source; no runtime state can transform `stop-fill` into `composer-stop-exact`, add a keys parameter to `ComposerTooltip`, or add focus/key/ARIA handling absent from control construction. No stale binary was used.

## Pass/fail matrix

| Check | Oracle reference | Candidate reference | Result | fleet45 overlap |
|---|---|---|---|---|
| Exact square stop SVG rect x3/y3/w10/h10/rx3 in both stop seats | `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:558-560,577-579` | `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:1203,1217; rust/crates/ui-prelude/src/generated/icons.rs:337-341,785-789` | **FAIL** | residual; input_bar.rs and icons.rs blobs byte-identical to fleet45 central028 candidate |
| primaryStops derivation | `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:376` | `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:179` | **PASS** | still passing |
| interruptible independent-stop derivation | `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:383` | `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:196-197` | **PASS** | still passing |
| Stop/Send hidden when session access excludes cancel/prompt | `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:63-65,548,564; packages/client/ui-conversation/README.md:103; packages/client/ui-conversation/tests/input-bar.client.spec.tsx:1419-1445` | `rust/apps/dsh-gpui/src/main.rs:12191-12194,19198-19200; rust/crates/api/remote-access/src/units/u009a/mod.rs:556-561; rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:241-245,1194` | **FAIL** | residual; main.rs changed elsewhere but relevant access wiring/hardcoded facts are unchanged |
| primaryDisabled stop availability | `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:66,381-382; packages/client/ui-conversation/src/client/apply.ts:469-480,559` | `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:191-195,1198` | **PASS-WITH-CAVEAT** | same caveat as fleet45: expression is observably equivalent in Session-backed states; hardwired access facts are the defect |
| Stop tooltip renders stopKeys keycaps and joined tooltip name | `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:59,549,565; packages/client/ui-conversation/src/client/apply.ts:286-295; packages/client/ui-primitives/src/Tooltip.tsx:217-224; packages/client/ui-conversation/tests/input-bar.client.spec.tsx:1161-1178` | `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:576-591,744-794` | **FAIL** | residual; input_bar.rs blob byte-identical |
| Native button aria/keyboard semantics: focusable, Enter/Space activation, aria-label/aria-busy | `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:550-556,566-574; packages/client/ui-conversation/tests/input-bar.client.spec.tsx:822-828,1163-1174` | `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:744-794,1194-1264` | **FAIL** | residual; input_bar.rs blob byte-identical |
| Mouse-down editor-focus preservation and click-to-Stop event | `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:328,555,572-574` | `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:725-732,1204-1212,1255-1263` | **PASS** | still passing |

## Defects and reproduction

### DEFECT-1-stop-glyph-geometry-inexact — residual
Both composer stop seats render stop-fill artwork (an 11x11 rounded-square path spanning 2.5..13.5 with radius about 1) instead of the oracle-exact 10x10 rect x3/y3/rx3. The exact composer-stop-exact asset exists but has no input_bar consumer.

- Oracle: `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:558-560,577-579`
- Candidate: `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:1203,1217; rust/crates/ui-prelude/src/generated/icons.rs:337-341,785-789`
- fleet45 overlap: residual; input_bar.rs and icons.rs blobs are byte-identical to fleet45 candidate 94dca89161d346718661593dcac0d0b06be36273 despite the later central visual-parity merge
- Reproduction: Open a running ordinary session in dsh-gpui and inspect either square stop glyph; compare against the React oracle. Static source is decisive because the SVG asset is embedded verbatim.

### DEFECT-2-session-access-denial-not-projected-to-composer — residual
The GPUI owner hardcodes prompt_denied=false and cancel_denied=false and refreshes only fileUploads/upload from remote access; the resource-scoped ClientAccessState API exists but main.rs contains no session/prompt or session/cancel access lookup and no remote_access_state.resource call. Therefore Stop is not withheld when session/cancel is excluded and Send is not withheld when session/prompt is excluded, contrary to the oracle contract and tests.

- Oracle: `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:63-65,548,564; packages/client/ui-conversation/README.md:103; packages/client/ui-conversation/tests/input-bar.client.spec.tsx:1419-1445`
- Candidate: `rust/apps/dsh-gpui/src/main.rs:12191-12194,19198-19200; rust/crates/api/remote-access/src/units/u009a/mod.rs:556-561; rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:241-245,1194`
- fleet45 overlap: residual; main.rs blob changed since fleet45 only outside this access projection, and the relevant diff-hit scan is empty
- Reproduction: Open a shared/read-only running Session whose access snapshot excludes session/prompt and/or session/cancel. Oracle hides Send/Stop buttons (while keyboard still reaches the Host for refusal); candidate facts can never represent those denials, so the buttons remain visible.

### DEFECT-3-stop-tooltip-missing-stopkeys — residual
Both stop tooltips omit the registered stopKeys keycaps (Esc Esc) and the joined tooltip accessible name. Candidate ComposerTooltip accepts only one label SharedString.

- Oracle: `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:59,549,565; packages/client/ui-conversation/src/client/apply.ts:286-295; packages/client/ui-primitives/src/Tooltip.tsx:217-224; packages/client/ui-conversation/tests/input-bar.client.spec.tsx:1161-1178`
- Candidate: `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:576-591,744-794`
- fleet45 overlap: residual; input_bar.rs blob is byte-identical to fleet45 candidate 94dca89161d346718661593dcac0d0b06be36273
- Reproduction: Hover or keyboard-focus a running composer's Stop control. Oracle exposes 'Stop generating Esc Esc' with two keycaps; candidate source can render only bare 'Stop generating'.

### DEFECT-4-no-button-keyboard-or-aria-semantics — residual
Composer stop/primary controls are click-only Stateful Divs with no focus handle, focus tracking, Enter/Space key activation, aria-label, or aria-busy analogue; the hidden label div is not an accessible-name mechanism.

- Oracle: `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:550-556,566-574; packages/client/ui-conversation/tests/input-bar.client.spec.tsx:822-828,1163-1174`
- Candidate: `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:744-794,1194-1264`
- fleet45 overlap: residual; input_bar.rs blob is byte-identical to fleet45 candidate 94dca89161d346718661593dcac0d0b06be36273
- Reproduction: Tab-navigate the composer and press Enter/Space on Stop/Send. Oracle native buttons are reachable/activatable and expose aria-label/aria-busy; candidate controls have no keyboard or accessibility-state path.

## Primary-state caveat carried forward

The symbolic primary-disabled expressions differ, but the narrow fleet45 correction remains valid: oracle `stopAction` is `undefined` when `cancelDenied` is true, and `apply.ts` always injects a concrete `stop` closure whenever `sessionId` exists (`apply.ts:559`); it omits `stop` only for the no-Session composer (`apply.ts:469-480`), where `running` cannot produce a visible stop-primary state. Therefore candidate `primary_disabled = cancel_denied` is observably equivalent for that narrow expression. The concrete defect is access projection: the GPUI owner hardcodes both access-denial facts false (`main.rs:19198-19199`) and wires only upload access (`main.rs:12191-12194`), despite the resource-scoped access API (`u009a/mod.rs:556-561`). This makes oracle-mandated hiding of Send/Stop unreachable.

## fleet46/fleet47 stale partial evidence

fleet46 (`31fa71b4669701467269b310d760e99e69779a77`) and fleet47 (`a70f8725f89a66a9ba425bb05e98adaf4003fe28`) both reported the same four defects, but they are corroborating stale partial evidence only, not the basis for this verdict. Blob comparison at exact fleet48 shows `input_bar.rs`, `icons.rs`, and `remote-access` unchanged from both; `main.rs` matches fleet47 but not fleet46/fleet45. Because central `5fbcc5e8` landed after those lanes, every check above was regenerated from `git show 95f4830e7a686e3877023d3e25579d64674e42f2:<path>` before classification. Machine details are in `fleet46-47-stale-partial-evidence.json`.

## Artifact index

- `result.json` — machine-readable verdict, defects, matrix, binary verification
- `static-analysis.json` — mechanical grep/branch facts, line refs, blob hashes, fleet45 diff scan
- `pass-fail-matrix.json` — matrix alone
- `candidate-static-excerpts.txt` / `oracle-static-excerpts.txt` — numbered exact source excerpts
- `binary-verification.json` / `build-manifest-copy.json` — runtime freshness evidence
- `commands.txt` — reproducible read-only commands
- `validate_static.py` — extraction/check generator used for this evidence
- `runtime-cli-verification.log` — UTC timestamp, sha256, and mtime command output
- `fleet46-47-stale-partial-evidence.json` — stale partial-artifact comparison and blob continuity
