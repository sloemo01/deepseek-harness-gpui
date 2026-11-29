# Lane stop-render-oracle-residual — fleet50 central2af candidate evidence

- Exact candidate: `2af33fae601a4cfcadca2582fa313f4737286564` (`2af33fae601a4cfcadca2582fa313f4737286564 2026-11-29T00:37:51-08:00 Keep browser resize observers safe across session navigation`)
- TypeScript oracle: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` at `/Users/devin/repos/deepseek-harness` (read-only; worktree status output `clean`)
- Validation started: `2026-11-29T08:49:14Z`; completed: `2026-11-29T08:50:15Z`
- Static source rule: every candidate excerpt/fact came from `git show 2af33fae601a4cfcadca2582fa313f4737286564:<path>` or `git grep 2af33fae601a4cfcadca2582fa313f4737286564`; the parent checkout was never switched and no product file was edited.
- fleet45 baseline: `94dca89161d346718661593dcac0d0b06be36273` (`94dca89161d346718661593dcac0d0b06be36273 2026-11-28T21:51:08-08:00 Merge remote-tracking branch 'origin/gpui-rust-rewrite' into vm3rem27/central7ee3-integration-validation`)
- fleet48 prior partial corroboration: `95f4830e7a686e3877023d3e25579d64674e42f2` (`95f4830e7a686e3877023d3e25579d64674e42f2 2026-11-28T23:30:18-08:00 Merge commit '5fbcc5e8b9079460c0a6d3521b2fbdad21741dfd' into vm3rem27/central7ee3-integration-validation`), treated as stale context only.
- Blob comparison candidate vs fleet45: `{'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs': False, 'rust/crates/ui-prelude/src/generated/icons.rs': True, 'rust/apps/dsh-gpui/src/main.rs': False, 'rust/crates/api/remote-access/src/units/u009a/mod.rs': True}`. Although `input_bar.rs` changed overall, the exact shared `circular_button` and `ComposerTooltip` regions are unchanged: `{'circular_button': {'candidate_sha256': 'c4ece9e5e5a11339ed694fc3e1128802f2e977ffcc1a0ac81c1738a4df8ca444', 'fleet45_sha256': 'c4ece9e5e5a11339ed694fc3e1128802f2e977ffcc1a0ac81c1738a4df8ca444', 'same_as_fleet45': True, 'candidate_len': 1745, 'fleet45_len': 1745}, 'composer_tooltip': {'candidate_sha256': 'cd392427b1c28180a3eb82caee12884a2e59f9ca02eb24b2c9540e77e4b3d875', 'fleet45_sha256': 'cd392427b1c28180a3eb82caee12884a2e59f9ca02eb24b2c9540e77e4b3d875', 'same_as_fleet45': True, 'candidate_len': 559, 'fleet45_len': 559}, 'stop_seats': {'candidate_sha256': 'a28a64f9fdaa5b2033b3254e4fa7ace3ad50478f2dbb00aebe673c018f9237fa', 'fleet45_sha256': 'b012757c44268d5bcc9fd6b9abb89b1ea55623166ec303ea60a6a533d73ab002', 'same_as_fleet45': False, 'candidate_len': 2393, 'fleet45_len': 2998}}`.
- Candidate-vs-fleet48 blob equality: `{'rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs': False, 'rust/crates/ui-prelude/src/generated/icons.rs': True, 'rust/apps/dsh-gpui/src/main.rs': False, 'rust/crates/api/remote-access/src/units/u009a/mod.rs': True}`; fleet48 evidence was not copied as a conclusion.

## Runtime freshness and serialization

- Required manifest: `/Users/devin/dsh-fleet50-runtime/build-manifest.json`.
- Poll 1 at `2026-11-29T08:49:14Z`: runtime dir exists=`False`, manifest present=`False`.
- Poll 2 at `2026-11-29T08:50:15Z`: runtime dir exists=`False`, manifest present=`False`.
- Binary build time: none available; sha256/mtime verification not possible; launch time none; screenshot time none.
- Runtime lock `/tmp/dsh50-runtime-lock`: not acquired because no dsh/dsh-gpui/app process was launched.
- Why static-only is valid here: runtime cannot transform `stop-fill` into `composer-stop-exact`, add stopKeys to a one-field tooltip type, add absent button focus/key/ARIA semantics, or change hardcoded access/blocked facts. No stale binary was used.

## Pass/fail matrix

| Check | Oracle reference | Candidate reference | Result | fleet45 overlap |
|---|---|---|---|---|
| Exact square stop SVG rect x3/y3/w10/h10/rx3 in both stop seats | `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:558-560,577-579` | `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:1109,1116; rust/crates/ui-prelude/src/generated/icons.rs:337-341,785-789` | **FAIL** | residual; generated icons blob is byte-identical and both input_bar stop seats still consume stop-fill even though input_bar was refactored |
| primaryStops derivation | `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:376` | `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:175` | **PASS** | still passing |
| interruptible independent-stop derivation | `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:383` | `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:192-193` | **PASS** | still passing |
| Stop/Send hidden when session access excludes cancel/prompt | `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:63-65,548,564; packages/client/ui-conversation/README.md:103; packages/client/ui-conversation/tests/input-bar.client.spec.tsx:1419-1445` | `rust/apps/dsh-gpui/src/main.rs:18837-18839; rust/crates/api/remote-access/src/units/u009a/mod.rs:556-561; rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:237-241,1100` | **FAIL** | residual and slightly expanded: prompt/cancel remain hardcoded false; unlike the fleet45 excerpt, current main.rs has no fileUploads/upload access projection either |
| primaryDisabled stop availability | `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:66,381-382; packages/client/ui-conversation/src/client/apply.ts:469-480,559` | `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:187-191` | **PASS-WITH-CAVEAT** | same caveat as fleet45: expression is observably equivalent in Session-backed states; hardwired access facts are the defect |
| Stop tooltip renders stopKeys keycaps and joined tooltip name | `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:59,549,565; packages/client/ui-conversation/src/client/apply.ts:286-295; packages/client/ui-primitives/src/Tooltip.tsx:217-224; packages/client/ui-conversation/tests/input-bar.client.spec.tsx:1161-1178` | `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:520-536,700-703,1100-1112,1146-1156` | **FAIL** | residual; exact ComposerTooltip region is unchanged from fleet45 |
| Native button aria/keyboard semantics: focusable, Enter/Space activation, aria-label/aria-busy | `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:550-556,566-574; packages/client/ui-conversation/tests/input-bar.client.spec.tsx:822-828,1163-1174` | `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:654-704,1100-1112,1146-1156` | **FAIL** | residual; exact circular-button region is unchanged from fleet45 even though input_bar.rs as a whole changed |
| Mouse-down editor-focus preservation and click-to-Stop event | `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:328,555,572-574` | `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:635-650,925-936,1100-1112,1146-1156` | **PASS-WITH-CAVEAT** | changed at this candidate; fleet45 had direct on_mouse_down propagation stop on the stop seats, while 2af33fae removes it. Static click emitters remain and the card mouse-down refocuses the editor, but runtime click cancellation impact is owned by the stop-click-cancel lane |
| Running blocked composer keeps Stop primary with a retained draft | `packages/client/ui-conversation/src/client/skeleton/ConversationContent.tsx:153-173; packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:158,376; packages/client/ui-conversation/tests/input-bar.client.spec.tsx:1396-1408` | `rust/apps/dsh-gpui/src/main.rs:18820; rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:155-157,175` | **FAIL** | newly identified in fleet50; the same hardcoded blocked=false existed in fleet45/fleet48 but was outside their reported matrix |

## Defects and reproduction

### DEFECT-1-stop-glyph-geometry-inexact — residual
Both composer stop seats still render `stop-fill` artwork (an 11x11 rounded-square path spanning 2.5..13.5) instead of the oracle-exact 10x10 rect x3/y3/rx3. The exact `composer-stop-exact` asset is registered but has no input_bar consumer.

- Oracle: `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:558-560,577-579`
- Candidate: `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:1109,1116; rust/crates/ui-prelude/src/generated/icons.rs:337-341,785-789`
- fleet45 overlap: residual; generated icons blob is byte-identical and both input_bar stop seats still consume stop-fill even though input_bar was refactored
- Reproduction: Open a running ordinary session in dsh-gpui and inspect either square stop glyph; compare against the React oracle. Static source is decisive because the SVG asset is embedded verbatim.

### DEFECT-2-session-access-denial-not-projected-to-composer — residual-expanded
The GPUI owner still hardcodes prompt_denied=false and cancel_denied=false, so Stop cannot be withheld when session/cancel is excluded and Send cannot be withheld when session/prompt is excluded. At this candidate main.rs no longer contains any fileUploads/upload remote-access projection either; upload_denied is instead derived from session/subagent shape. The resource-scoped ClientAccessState API exists but is not used for composer facts.

- Oracle: `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:63-65,548,564; packages/client/ui-conversation/README.md:103; packages/client/ui-conversation/tests/input-bar.client.spec.tsx:1419-1445`
- Candidate: `rust/apps/dsh-gpui/src/main.rs:18837-18839; rust/crates/api/remote-access/src/units/u009a/mod.rs:556-561; rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:237-241,1100`
- fleet45 overlap: residual and slightly expanded: prompt/cancel remain hardcoded false; unlike the fleet45 excerpt, current main.rs has no fileUploads/upload access projection either
- Reproduction: Open a shared/read-only running Session whose access snapshot excludes session/prompt and/or session/cancel. Oracle hides Send/Stop buttons; candidate facts can never represent those denials, so the buttons remain visible.

### DEFECT-3-stop-tooltip-missing-stopkeys — residual
Both stop tooltips omit the registered stopKeys keycaps (Esc Esc) and the joined tooltip accessible name. Candidate ComposerTooltip still accepts only one label SharedString and the stop seats pass no keys.

- Oracle: `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:59,549,565; packages/client/ui-conversation/src/client/apply.ts:286-295; packages/client/ui-primitives/src/Tooltip.tsx:217-224; packages/client/ui-conversation/tests/input-bar.client.spec.tsx:1161-1178`
- Candidate: `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:520-536,700-703,1100-1112,1146-1156`
- fleet45 overlap: residual; exact ComposerTooltip region is unchanged from fleet45
- Reproduction: Hover or keyboard-focus a running composer's Stop control. Oracle exposes 'Stop generating Esc Esc' with two keycaps; candidate source can render only bare 'Stop generating'.

### DEFECT-4-no-button-keyboard-or-aria-semantics — residual
Composer stop/primary controls remain click-only Stateful Divs in the shared circular-button path: no focus handle, focus tracking, Enter/Space key activation, aria-label, or aria-busy analogue. The hidden label div is not an accessible-name mechanism; focus/key handlers elsewhere in input_bar belong to the workspace trigger, not these buttons.

- Oracle: `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:550-556,566-574; packages/client/ui-conversation/tests/input-bar.client.spec.tsx:822-828,1163-1174`
- Candidate: `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:654-704,1100-1112,1146-1156`
- fleet45 overlap: residual; exact circular-button region is unchanged from fleet45 even though input_bar.rs as a whole changed
- Reproduction: Tab-navigate the composer and press Enter/Space on Stop/Send. Oracle native buttons are reachable/activatable and expose aria-label/aria-busy; candidate controls have no keyboard or accessibility-state path.

### DEFECT-5-blocked-composer-stop-state-unrepresentable — new-latent-residual
The GPUI owner hardcodes InputBarFacts.blocked=false even though the Rust composer-block model exists and the oracle owner passes composerBlock through. In a running blocked composer with a retained draft, the oracle keeps an enabled Stop as primary; the candidate cannot represent that fact, so primaryStops is false for a non-empty draft and the control becomes an enabled busy Send/Queue instead of Stop.

- Oracle: `packages/client/ui-conversation/src/client/skeleton/ConversationContent.tsx:153-173; packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:158,376; packages/client/ui-conversation/tests/input-bar.client.spec.tsx:1396-1408`
- Candidate: `rust/apps/dsh-gpui/src/main.rs:18820; rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:155-157,175`
- fleet45 overlap: newly identified in fleet50; the same hardcoded blocked=false existed in fleet45/fleet48 but was outside their reported matrix
- Reproduction: Open a running Session whose composer is blocked (for example no usable model) while a draft is retained. Oracle test 'running blocked composer keeps Stop with a retained draft' expects an enabled Stop; candidate hardcoded blocked=false makes empty=false and blocked=false, so primaryStops cannot hold.

## Mouse-down change since fleet45

The fleet45 input bar stop seats had direct `.on_mouse_down(... cx.stop_propagation())` handlers. At exact candidate 2af33fae those handlers are absent; the click emitters remain, and the card-level mouse-down path still focuses the editor. This render-oracle lane therefore records mouse focus/click wiring as **PASS-WITH-CAVEAT**, not an unqualified pass. Any live cancellation regression from that event-ordering change belongs to the parallel `stop-click-cancel-residual` lane; no runtime conclusion is made here because the fleet50 manifest was absent.

## Primary-state caveat carried forward

The symbolic primary-disabled expressions differ, but the narrow fleet45 correction remains valid: oracle `stopAction` is `undefined` when `cancelDenied` is true, and `apply.ts` always injects a concrete `stop` closure whenever `sessionId` exists (`apply.ts:559`); it omits `stop` only for the no-Session composer (`apply.ts:469-480`), where `running` cannot produce a visible stop-primary state. Therefore candidate `primary_disabled = cancel_denied` is observably equivalent for that narrow expression. The concrete access defect is projection: the GPUI owner hardcodes both access-denial facts false (`main.rs:18837-18838`) and, at this candidate, has no composer access lookup at all. This makes oracle-mandated hiding of Send/Stop unreachable. Separately, `blocked:false` (`main.rs:18820`) makes the oracle's running-blocked/retained-draft Stop primary state unreachable even though the symbolic primaryStops branch is correct.

## Artifact index

- `result.json` — machine-readable verdict, defects, matrix, runtime probes
- `static-analysis.json` — mechanical branch facts, line refs, blob hashes, region hashes
- `pass-fail-matrix.json` — matrix alone
- `candidate-static-excerpts.txt` / `oracle-static-excerpts.txt` — numbered exact source excerpts
- `git-grep-evidence.txt` — exact-commit grep evidence for access/stop terms
- `binary-verification.json` / `build-manifest-copy.json` — runtime freshness evidence; no binary copied
- `commands.txt` — reproducible read-only commands
- `validate_static.py` — extraction/check generator used for this evidence
