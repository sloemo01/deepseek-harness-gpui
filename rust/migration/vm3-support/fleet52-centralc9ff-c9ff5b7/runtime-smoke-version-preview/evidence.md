# fleet52 runtime smoke — version and preview notice

## Verdict

**FAIL** at exact direct central candidate `c9ff5b7565c004d124b2c523119c712b01256938` (`c9ff5b7`). Three fleet45 preview-notice defects remain residual; the fleet45 `dsh --version` defect is fixed. Clean boot/paint, modal compositing, implicit-dismissal blocking, wheel-scroll + mouse acknowledgement, and the CLI version oracle pass. No new lane defect was established.

## Exact inputs and timing

- TypeScript oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.
- Rust candidate blob continuity: `git cat-file -t c9ff5b7565c004d124b2c523119c712b01256938` returned `commit`; static files were read with exact `git show c9ff5b75...:<path>`, never mutable branch state.
- Candidate commit metadata: subject `Reuse shared Agent presets cards in the browser`, committer date `2026-11-29T01:55:39-08:00` (`commit-metadata.txt`).
- Binaries under test: `/Users/devin/dsh-fleet52-runtime/dsh` and `/Users/devin/dsh-fleet52-runtime/dsh-gpui`.
- Manifest candidate exact: `c9ff5b7565c004d124b2c523119c712b01256938`; `built_at=2026-11-29T09:59:45.796335+00:00`.
- Binary verification: both sha256 and sizes exactly match `binary-verification.json` / `runtime-summary.json`:
  - `dsh`: `696a3b4f4feb43f4f23c468dbd2679fda328a9908a416c3d4ee13eeb6cc47f40`, 58411904 bytes, manifest mtime `2026-11-29T09:59:45.547286+00:00`
  - `dsh-gpui`: `a4e46b5376732fe9624fa790c14389fb3770b159a9058bd7489ee1ba08215746`, 59335840 bytes, manifest mtime `2026-11-29T09:59:45.675407+00:00`
- Runtime serialization: atomic mkdir `/tmp/dsh52-runtime-lock`. This lane waited behind other fleet52 owners rather than stealing the lock; final owner was `runtime-smoke-version-preview`, pid 27685, acquired `2026-11-29T10:03:36.463585Z` before the first CLI/GUI process and released after process termination/temp cleanup at `10:03:52.054137Z`. See `logs/lock-observation.txt`.
- Runtime: CLI probe `2026-11-29T10:03:36.514972Z`; GUI launch `2026-11-29T10:03:36.523457Z`; first pid-owned window screenshot `2026-11-29T10:03:37.031675Z` (+0.508s); backend-ready detection ended `2026-11-29T10:03:39.066482Z`; settled modal screenshot `2026-11-29T10:03:40.152718Z`; final screenshot `2026-11-29T10:03:51.020476Z`; cleanup `2026-11-29T10:03:52.054123Z`.
- Window: pid-owned `dsh-gpui` window 1232, `x=160 y=190 w=1280 h=820`, pid 54501.
- Lane temp state `/tmp/dsh52-runtime-smoke-version-preview` and helper `/tmp/dsh52-rsvp-find-window` were removed; `runtime-summary.json runtime_state_removed=true`.

## Runtime matrix

| behavior | result | evidence |
| --- | --- | --- |
| Launch, no crash, backend ready | PASS | pid 54501 stayed alive through interactions; `panic_in_stderr=false`; stderr contains only `backend Starting`/`backend Ready` |
| Clean boot / first observable paint | PASS | first pid-owned capture `00a-paint-early-aa.png` at +0.508s is fully composed; no blank/torn frame |
| Preview modal atomicity/compositing | PASS | the first capture containing the modal (`00b-paint-early-ab.png`, +0.714s) is fully composed and byte-stable through `04`; no partial/torn composite was observed. No intermediate fade frame happened to be sampled because the modal appeared between `00a` and `00b`. |
| Copy exactness | PASS-static | `static-analysis.json` says title/body/Continue/error literals exactly match the TS oracle |
| Initial content completeness | **FAIL — RSVP-001 residual** | `04-settled-preview-modal.png` clips the second paragraph and Continue; `09-after-modal-scroll.png` reveals them only after wheel scrolling |
| Implicit dismissal blocked | PASS | `05-after-escape.png`, `06-after-backdrop-click.png`, and settled capture are byte-identical; `runtime-capture-analysis.json` has `implicit_dismissal_static=true` |
| Keyboard containment / inert underlay | **FAIL — RSVP-002 residual** | Tab is unchanged (`07`), while Enter collapses the sidebar beneath the still-open modal (`08`) |
| Positive acknowledgement/dismissal | PASS after wheel scroll + mouse click, with keyboard/initial-visibility caveats | detector found primary fill at screenshot x=849,y=469; screen click x=1009,y=659; `10-after-continue-click.png` shows modal gone. Initial visibility and keyboard path still fail under RSVP-001/002 |
| Reduced-motion behavior | **FAIL — RSVP-003 residual static mismatch** | shell hardcodes `reduce_motion:false`; oracle media query disables animation |
| `dsh --version` oracle behavior | PASS — RSVP-004 fixed | exit 0, stdout exactly `0.2.3-alpha.2\n`, stderr empty at `2026-11-29T10:03:36.514972Z` |

The final `11-after-composer-probe.png` is retained but is not a pass/fail row: after the RSVP-002 sidebar collapse, the scripted x=1094 composer click fell outside the narrower composer geometry, so that probe neither proves nor disproves composer editing. Modal dismissal itself is established independently by `10-after-continue-click.png`.

## Defects

Full reproduction/oracle/Rust references are in `defects.json`.

### RSVP-001 residual — clipped initial notice

At 1280x820 the settled preview notice ends immediately after the first paragraph. The newline-separated second paragraph and primary Continue button are initially absent. Eight line-scroll-wheel events reveal them. The oracle renders both paragraphs and the button in the same card, and the 1280x820 default surface has sufficient room; the Rust card's constrained scroll arrangement therefore leaves required content/action initially out of view. `welcome_view.rs` and `copy.rs` are byte-identical to fleet45, and fresh runtime reproduced the same user-visible clipping.

### RSVP-002 residual — keyboard isolation/inert-underlay failure

The oracle puts the app root inert while the modal is mounted and gives the modal layer Tab focus ownership. Exact-candidate runtime evidence is contrary: Escape/backdrop/Tab leave pixels unchanged, but Enter collapses the left sidebar beneath the still-open modal. Exact Rust source still does not treat the welcome notice as a shell-blocking modal in `shortcut_modal`, even though `WelcomeNotice::is_visible()` exists. A mouse click after scrolling does dismiss, so this is not an absence of all dismissal paths; it is a keyboard/focus/underlay defect.

### RSVP-003 residual — reduced motion ignored

Oracle `Modal.module.css:55-57` removes animation for `prefers-reduced-motion: reduce`, and the Rust unit contract (`u155c/README.md:10`) requires the system reduced-motion setting. Exact candidate `rust/apps/dsh-gpui/src/main.rs:8822` still hardcodes `reduce_motion: false`, so `welcome_view.rs:300-314` always animates opacity.

## Exact source comparison anchors

Static comparison used immutable exact candidate blobs, not mutable branch state.

- Rust shell mount: `rust/apps/dsh-gpui/src/main.rs:8796-8837`; `reduce_motion:false` at line 8822.
- Rust shell overlay shortcut decision: `rust/apps/dsh-gpui/src/main.rs:9506-9511`; only account/settings overlays are reported.
- Rust shell appends onboarding overlay: `rust/apps/dsh-gpui/src/main.rs:20959-20968`.
- Rust `WelcomeNotice::is_visible`: `rust/crates/client/ui-settings-models/src/units/u155c/welcome_view.rs:95-101`.
- Rust modal key handler: `welcome_view.rs:150-190`.
- Rust modal render/scroll/action structure: `welcome_view.rs:241-294`.
- Rust opacity animation/reduced-motion gate: `welcome_view.rs:300-314`; root overlay listener at 316-329.
- Rust copy literals: `copy.rs:316-325`; exact match.
- Rust CLI parse/version print: `rust/apps/dsh/src/config.rs:272`; `rust/apps/dsh/src/main.rs:48-50`.
- Oracle modal inert/focus: `packages/client/ui-settings-models/src/client/OnboardingModal.tsx:26-50`; `packages/client/ui-primitives/src/useModalLayer.ts:45-112`.
- Oracle notice: `WelcomeNotice.tsx:57-75`; exact body at `locales.ts:168-170`.
- Oracle modal/card sizing: `OnboardingModal.module.css:1-33`; `WelcomeNotice.module.css:22-35`.
- Oracle reduced-motion: `packages/client/ui-primitives/src/Modal.module.css:55-57`.
- Oracle CLI version: `apps/cli/src/bin.ts:27-29`; `apps/cli/src/args.ts:154`; version source `packages/boot/app-boot/package.json:4` = `0.2.3-alpha.2`.

## fleet45 disposition

| fleet45 defect | disposition at c9ff5b75 | basis |
| --- | --- | --- |
| RSVP-001 clipped notice/Continue | residual | fresh runtime reproduced initial clipping and scroll-only revelation |
| RSVP-002 keyboard isolation/inert underlay | residual | fresh runtime reproduced Enter activating sidebar beneath modal; exact source still excludes welcome notice from shell modal handling |
| RSVP-003 reduced motion ignored | residual | exact source still hardcodes `reduce_motion:false` |
| RSVP-004 `dsh --version` exit 1 | fixed | fresh exact binary exits 0 with exact stdout `0.2.3-alpha.2\n` and empty stderr |

New defects in this lane: none established.

## Artifact map

- `result.json` — final machine-readable verdict.
- `pass-fail-matrix.json` — row-level matrix.
- `defects.json` — three defects, reproduction and fleet45 overlap.
- `runtime-summary.json`, `runtime-capture-analysis.json` — runtime facts and byte-hash analysis.
- `logs/runtime-actions.jsonl` — exact actions/timestamps/screenshot hashes.
- `logs/lock-observation.txt` — serialization evidence.
- `logs/dsh-version.stdout`, `logs/dsh-version.stderr`, `logs/dsh-gpui.stdout.log`, `logs/dsh-gpui.stderr.log` — process output (ephemeral local web token redacted from stdout log).
- `screenshots/` — pid-owned window captures plus one pre-window full-screen fallback.
- `static-analysis.json`, `evidence-static.md`, `excerpts/` — exact-source and oracle comparison.
- `commands.txt` — validation/analysis command list.

No product source was edited, committed, pushed, or branch-switched. No cargo build, dependency install, broad test suite, or extra worktree was performed. Lane temp runtime state was removed; the lock was released after process termination.
