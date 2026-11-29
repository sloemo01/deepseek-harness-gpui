# runtime-smoke-version-preview — central4265 / 4265dcae

## Verdict

**FAIL** at exact candidate `4265dcaee0524760e053106a80a1dab890e3831f`. The manifest-fresh binaries boot cleanly, the first window paints without black frames or a panic, the backend reaches Ready, the startup workspace/session UI appears, the Preview Notice mounts as one composited mask+dialog, implicit Escape/backdrop dismissal remains blocked, and ordinary `dsh` version probes exactly match the TypeScript/React oracle. Four defects are present: residual RSVP-001 initial modal clipping, residual RSVP-002 keyboard/underlay containment, residual RSVP-003 reduced-motion hardcoding, and newly measured RSVP-006 environment-dependent version output.

Machine-readable verdicts: `result.json`, `defects.json`, `pass-fail-matrix.json`, `runtime-timings.json`, `runtime-behavior-analysis.json`, `runtime-capture-analysis.json`, `static-analysis.json`.

## Exact runtime provenance and timestamps

- Manifest: `/Users/devin/dsh-fleet57-runtime/build-manifest.json`, candidate `4265dcaee0524760e053106a80a1dab890e3831f`, built `2026-11-29T13:44:49.602918+00:00`.
- `/Users/devin/dsh-fleet57-runtime/dsh`: sha256 `09e54515931bff0ff1ce0f12511218d4191d5ef0063a95c0cbfc488d37eae6f5`, size `60634464`, mtime `2026-11-29T13:44:49.457772+00:00`; exact manifest match.
- `/Users/devin/dsh-fleet57-runtime/dsh-gpui`: sha256 `7363318b4b0651c3a75243ad614fdfac1519ca85cbd73e592d3a0ef60690a1a0`, size `60595840`, mtime `2026-11-29T13:44:49.500071+00:00`; exact manifest match.
- Runtime worktree `/Users/devin/dsh-central-baea` HEAD exactly `4265dcaee0524760e053106a80a1dab890e3831f` (`central-baea-checkout-verification.txt`).
- Runtime lock `/tmp/dsh57-runtime-lock` owner was `lane=runtime-smoke-version-preview`, pid `32197`, owner timestamp `2026-11-29T14:02:34Z`; the validator logged acquisition at `2026-11-29T14:02:35.459191Z` and released at `2026-11-29T14:03:14.674478Z`.
- CLI probes began `2026-11-29T14:02:35.591078Z`. GUI launched `2026-11-29T14:02:35.624746Z` as pid `32373`, cwd `/Users/devin/dsh-central-baea`, with fresh isolated HOME/profile/instance state and no shared payload cache.
- First pid-owned window capture `2026-11-29T14:02:36.100637Z`; backend Ready `2026-11-29T14:02:54.978949Z`; settled Preview Notice capture `2026-11-29T14:02:58.067395Z`; final screenshot `2026-11-29T14:03:09.855828Z`; controlled cleanup finished `2026-11-29T14:03:14.674463Z`.
- Window geometry was exactly `1280x820` at x `160`, y `190`.
- `logs/dsh-gpui.stderr.log` contains only `backend Starting` and `backend Ready`; `panic_in_stderr=false`. The process remained alive through interaction and was then terminated deliberately (`final_exit=-15`). Runtime temp state was removed (`runtime_state_removed=true`).

## Version oracle behavior

Pass for the ordinary oracle surface: `dsh --version`, `dsh -V`, `dsh custom --version`, and `dsh --version` in a cwd containing a conflicting `.env` all exited 0 with stdout exactly `0.2.3-alpha.2\n` and empty stderr (`runtime-behavior-analysis.json` `cli_results`). This matches oracle `apps/cli/src/args.ts:146-155`, `apps/cli/src/bin.ts:26-29`, `packages/boot/app-boot/package.json` version `0.2.3-alpha.2`, and the oracle built-bin test at `apps/cli/tests/built-bin.e2e.ts:644-653`.

Fail for the newly probed environment edge: with `DSH_RUNTIME_VERSION=9.9.9-oracle-mismatch-probe`, exact binary output was `9.9.9-oracle-mismatch-probe\n` (`logs/dsh-version-runtime-env-override.stdout`). Oracle `getDshRuntimeVersion` reads and validates only the app-boot package manifest (`packages/boot/app-boot/src/plugin-compatibility.ts:38-51`) and never consults that variable. Exact Rust source reads any non-empty value at `rust/crates/boot/app-boot/src/units/u093a/compatibility.rs:184-189`.

## Clean boot/paint, startup session, and modal atomicity/content

- Early pid-owned captures `screenshots/00a` through `03` paint the shell/hero cleanly; no black frame, crash, or panic appears. The transient `Reconnecting...` state in early boot resolves when backend Ready is logged.
- By the settled capture, the default workspace and a `New Session` row are visible, so the startup workspace/session path reached the UI. The Preview Notice mounted at `2026-11-29T14:02:58.067395Z`.
- Modal atomicity passed: one mask and one dialog composite together; `mask_fraction=0.5832831554878048`, with no duplicate/torn modal in the capture.
- Copy exactness passed mechanically and visually: `static-analysis.json` reports exact literal matches for `welcomeTitle`, full double-paragraph `welcomeBody`, `welcomeContinue`, and `welcomeError`.
- Positive dismissal passed after diagnostic scrolling: the Continue detector found one primary candidate at crop x802-897/y452-487 (center 849,469), the click at `2026-11-29T14:03:06.092195Z` dismissed the modal (`mask_fraction=0` in `10-after-continue-click.png`), and `screenshots/11-after-composer-probe.png` shows `preview dismissal probe` accepted in the composer.

## Static candidate delta

`relevant-diff-fleet56-to-candidate.txt` is empty for the implicated Rust files. `static-analysis.json` blob continuity shows `welcome_view.rs`, `copy.rs`, `main.rs`, `dsh/src/config.rs`, `dsh/src/main.rs`, and `compatibility.rs` are byte-identical between fleet56 central7119 and exact central4265. Thus the fleet56 conclusions are not blindly copied: central4265 contains the same implementation, and the fresh runtime above directly reproduces the user-visible behavior. Several central4265 screenshots are even byte-identical to fleet56 (`fleet56_same_sha256=true` for 04, 05, 06, 08, 09, and 10).

## Defects

### RSVP-001 — residual — initial clipping of the second paragraph and Continue

At the oracle default 1280x820 geometry, `screenshots/04-settled-preview-modal.png` initially shows the title and first paragraph only; the second paragraph and Continue are clipped. The machine detector finds no primary button initially (`initial_primary_button_detected=false`). After explicit wheel scrolling, `screenshots/09-after-modal-scroll.png` shows the second paragraph and Continue, and the detector finds the primary control (`after_scroll_primary_button_detected=true`). Exact source still uses a 600px dialog and internal `overflow_y_scroll` child at `welcome_view.rs:241-293`. Oracle layout/content references are `WelcomeNotice.tsx:57-75`, `OnboardingModal.module.css:1-14`, and `locales.ts:168-171`.

### RSVP-002 — residual — keyboard/inert-underlay mismatch

Escape and backdrop click correctly do not dismiss the modal: captures 04, 05, 06, and 07 are byte-identical (`d227f6ed…`). Pressing Enter at `2026-11-29T14:03:03.422053Z` does not activate Continue. Instead `screenshots/08-after-enter.png` collapses the underlying left rail while the modal remains. Objective probes corroborate this: pixels x80/x150,y500 change from sidebar dark `[128,129,135]` to masked content `[194,194,194]`, while modal mask fraction remains nonzero and rises to `0.7504392149390244` because more masked underlay is exposed. Exact source still has zero shell `WelcomeNotice.is_visible()` uses and `shortcut_modal` covers account/settings only (`main.rs:9343-9348`), unlike oracle root-inert plus modal-layer keyboard ownership (`OnboardingModal.tsx:26-50`, `useModalLayer.ts:73-95`).

### RSVP-003 — residual — reduced motion hardcoded off

Exact candidate `rust/apps/dsh-gpui/src/main.rs:8653` constructs `WelcomeOverlay` with `reduce_motion: false` unconditionally; `welcome_view.rs:300-314` therefore always selects the opacity animation path. Oracle `packages/client/ui-primitives/src/Modal.module.css:55-57` disables modal animation under `prefers-reduced-motion: reduce`.

### RSVP-006 — new — environment override changes `dsh --version` unlike the oracle

As described above, the exact binary prints the non-empty `DSH_RUNTIME_VERSION` value. Even if this was intended as a release-embedding escape hatch, it is externally perceptible behavior absent from the oracle and can also affect the shared runtime-version/compatibility source. Ordinary unset-environment behavior is correct; severity is low because the mismatch requires the variable to be set.

## Fixed dispositions

- RSVP-004 remains **fixed**: implicit Escape/backdrop dismissal is blocked (byte-identical 04/05/06 captures).
- RSVP-005 remains **fixed**: startup session installation reaches the UI and the Preview Notice mounts in the authoritative fresh-payload run.
- No central4265 regression was found in clean boot/paint, modal atomicity, copy exactness, positive dismissal, or ordinary version output.

## Harness corrections and non-authoritative attempt

`invalid-attempt-wrong-artifact-path/` is quarantined. The first runtime attempt used a missubstituted artifact path (`fleet57-central4265-71192ad`) inside the copied harness. Because `macgui.py` and `find-window.swift` were absent at that wrong path, keyboard/mouse interaction did not execute; its interaction evidence is non-authoritative. It did confirm binary/version/boot/modal presence but is not the evidence of record. The accidental out-of-scope originals were copied into the quarantine and left in place because this lane was forbidden from deleting files outside its assigned artifact/temp scope; the parent coordinator may remove `/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet57-central4265-71192ad/runtime-smoke-version-preview` after fleet review.

During lock acquisition, one same-lane racing process acquired the lock immediately before being stopped. Its pid was verified dead before that same-lane stale lock was removed; no other lane's lock was stolen or overwritten. The authoritative run above is the pid-32197 lock owner and the evidence of record.

## Artifact and cleanup discipline

The artifact contains screenshots, logs, JSON, scripts, hashes, and small exact-source excerpts only — no product binaries, node_modules, payload caches, target directories, or extraction trees. `/tmp/dsh57-runtime-smoke-version-preview` and `/tmp/dsh57-rsvp-find-window` are absent after the authoritative run; `/tmp/dsh57-rsvp-lock-wrapper` was removed after validation. The fleet lock was released at `2026-11-29T14:03:14.674478Z`.

## Oracle/static reference indexes

See `rust-refs.txt`, `oracle-refs.txt`, `static-analysis.json`, `excerpts/`, `pass-fail-matrix.json`, and `artifact-hashes.json`. Exact oracle commit: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.
