# fleet51 runtime smoke — version and preview notice

## Verdict

**FAIL** at exact direct central candidate `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0` (`43a8b50`). Three fleet45 preview-notice defects remain residual; the fleet45 `dsh --version` defect is fixed. Clean boot/paint, modal compositing, implicit-dismissal blocking, wheel-scroll + mouse acknowledgement, and the CLI version oracle pass.

## Exact inputs and timing

- TypeScript oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.
- Rust candidate blob continuity: `git cat-file -t 43a8b500b647d1f89bd4100fd6a8a2da04bec9a0` returned `commit`; static files were read with exact `git show 43a8b500...:<path>`.
- Binaries under test: `/Users/devin/dsh-fleet51-runtime/dsh` and `/Users/devin/dsh-fleet51-runtime/dsh-gpui`.
- Manifest candidate exact: `43a8b500b647d1f89bd4100fd6a8a2da04bec9a0`; `built_at=2026-11-29T09:24:01.185045+00:00`.
- Binary verification: both sha256 and sizes exactly match `binary-verification.json` / `runtime-summary.json`:
  - `dsh`: `be62aee2580458e204500ab219d94e7d59dcc6fd544984ff34e035013b6ecea3`, 58126752 bytes
  - `dsh-gpui`: `cf5f032354012adb096204fa55e91c0b5eb1c6f6888c5e52fa1d6a26abd49a67`, 59335840 bytes
- Runtime serialization: atomic mkdir `/tmp/dsh51-runtime-lock`. This lane waited rather than stealing earlier owners; final owner was `runtime-smoke-version-preview`, pid 98905, acquired before the 09:40:46 probe and released after cleanup around 09:41:01. See `logs/lock-observation.txt`.
- Improved/final runtime: CLI probe `2026-11-29T09:40:46.738182Z`; GUI launch `2026-11-29T09:40:46.744837Z`; backend-ready detection ended `2026-11-29T09:40:48.665125Z`; first pid-owned window screenshot `2026-11-29T09:40:47.239353Z`; settled modal screenshot `2026-11-29T09:40:49.735482Z`; final screenshot `2026-11-29T09:41:00.454587Z`; cleanup `2026-11-29T09:41:01.474019Z`.
- Window: pid-owned `dsh-gpui` window 1185, `x=160 y=190 w=1280 h=820`, pid 1319.
- Earlier run1 evidence is preserved under `screenshots/run1-*` and `logs/runtime-actions-run1.jsonl`; its fallback click missed because the first detector was too strict. The final improved run supersedes that click while reproducing identical early/modal behavior.

## Runtime matrix

| behavior | result | evidence |
| --- | --- | --- |
| Launch, no crash, backend ready | PASS | pid 1319 stayed alive through interactions; `panic_in_stderr=false` in `runtime-summary.json` |
| Clean boot / first observable paint | PASS | first pid-owned capture `00a-paint-early-aa.png` at +0.495s is fully composed; no blank/torn frame |
| Preview modal atomicity/compositing | PASS | `00a` is a coherent translucent fade; `00b` onward is stable; run1 independently sampled a coherent mid-fade frame. No partial/torn frame |
| Copy exactness | PASS-static | `static-analysis.json` says title/body/Continue/error literals exactly match the TS oracle |
| Initial content completeness | **FAIL — RSVP-001 residual** | `04-settled-preview-modal.png` clips the second paragraph and Continue; `09-after-modal-scroll.png` reveals them only after wheel scrolling |
| Implicit dismissal blocked | PASS | `05-after-escape.png`, `06-after-backdrop-click.png`, and settled capture are byte-identical; `runtime-capture-analysis.json` has `implicit_dismissal_static=true` |
| Keyboard containment / inert underlay | **FAIL — RSVP-002 residual** | Tab is unchanged (`07`), while Enter collapses the sidebar beneath the still-open modal (`08`) |
| Positive acknowledgement/dismissal | PASS after wheel scroll + mouse click, with keyboard caveat | detector found primary fill at screenshot x=849,y=469; screen click x=1009,y=659; `10-after-continue-click.png` shows modal gone. Initial visibility and keyboard path still fail under RSVP-001/002 |
| Reduced-motion behavior | **FAIL — RSVP-003 residual static mismatch** | shell hardcodes `reduce_motion:false`; oracle media query disables animation |
| `dsh --version` oracle behavior | PASS — RSVP-004 fixed | exit 0, stdout exactly `0.2.3-alpha.2\n`, stderr empty at 09:40:46.738182Z |

## Defects

Full reproduction/oracle/Rust references are in `defects.json`.

### RSVP-001 residual — clipped initial notice

At 1280x820 the settled preview notice ends immediately after the first paragraph. The newline-separated second paragraph and primary Continue button are initially absent. Eight line-scroll-wheel events reveal them. The oracle renders both paragraphs and the button in the same card, and the 1280x820 default surface has sufficient room; the Rust card's constrained scroll arrangement therefore leaves required content/action initially out of view.

### RSVP-002 residual — keyboard isolation/inert-underlay failure

The oracle puts the app root inert while the modal is mounted and gives the modal layer Tab focus ownership. Exact-candidate runtime evidence is contrary: Escape/backdrop/Tab leave pixels unchanged, but Enter collapses the left sidebar beneath the still-open modal. Exact Rust source still does not treat the welcome notice as a shell-blocking modal in `shortcut_modal`, even though `WelcomeNotice::is_visible()` exists. A mouse click after scrolling does dismiss, so this is not an absence of all dismissal paths; it is a keyboard/focus/underlay defect.

### RSVP-003 residual — reduced motion ignored

Oracle `Modal.module.css:55-57` removes animation for `prefers-reduced-motion: reduce`, and the Rust unit contract (`u155c/README.md:10`) requires the system reduced-motion setting. Exact candidate `rust/apps/dsh-gpui/src/main.rs:8822` still hardcodes `reduce_motion: false`, so `welcome_view.rs:300-314` always animates opacity.

## Exact source comparison anchors

Static comparison used immutable exact candidate blobs, not mutable branch state.

- Rust shell mount: `rust/apps/dsh-gpui/src/main.rs:8815-8823`; `reduce_motion:false` at line 8822.
- Rust shell overlay shortcut decision: `rust/apps/dsh-gpui/src/main.rs:9506-9511`; only account/settings overlays are reported.
- Rust shell appends onboarding overlay: `rust/apps/dsh-gpui/src/main.rs:20959-20968`.
- Rust `WelcomeNotice::is_visible`: `rust/crates/client/ui-settings-models/src/units/u155c/welcome_view.rs:95-101`.
- Rust modal key handler: `welcome_view.rs:150-190`.
- Rust modal render/scroll/action structure: `welcome_view.rs:241-294`.
- Rust opacity animation/reduced-motion gate: `welcome_view.rs:300-314`; root overlay listener at 316-329.
- Rust copy literals: `copy.rs:316-325`; exact match.
- Rust CLI parse/version print: `rust/apps/dsh/src/config.rs:272`; `rust/apps/dsh/src/main.rs:48-50`.
- Rust runtime version fallback: `rust/crates/boot/app-boot/src/units/u093a/compatibility.rs:184-188`, `0.2.3-alpha.2`.
- Oracle modal inert/focus: `packages/client/ui-settings-models/src/client/OnboardingModal.tsx:26-50`; `packages/client/ui-primitives/src/useModalLayer.ts:45-112`.
- Oracle notice: `WelcomeNotice.tsx:57-75`; exact body at `locales.ts:168-170`.
- Oracle modal/card sizing: `OnboardingModal.module.css:1-33`; `WelcomeNotice.module.css:22-35`.
- Oracle reduced-motion: `packages/client/ui-primitives/src/Modal.module.css:55-57`.
- Oracle CLI version: `apps/cli/src/bin.ts:27-29`; `apps/cli/src/args.ts:154`; version source `packages/boot/app-boot/package.json:4` = `0.2.3-alpha.2`.

## Artifact map

- `result.json` — final machine-readable verdict.
- `pass-fail-matrix.json` — row-level matrix.
- `defects.json` — three defects, reproduction and fleet45 overlap.
- `runtime-summary.json`, `runtime-capture-analysis.json` — final runtime facts and byte-hash analysis.
- `runtime-summary-run1.json`, `runtime-capture-analysis-run1.json`, `logs/runtime-actions-run1.jsonl` — preserved first-pass runtime evidence.
- `logs/runtime-actions.jsonl` — final exact actions/timestamps/screenshot hashes.
- `screenshots/` — final captures plus `run1-*` preservation.
- `static-analysis.json`, `evidence-static.md`, `excerpts/` — exact-source and oracle comparison.
- `commands.txt` — validation/analysis command list.

No product source was edited, committed, pushed, or branch-switched. No cargo build, dependency install, or extra worktree was performed. Lane temp runtime state was removed; the lock was released after process termination.
