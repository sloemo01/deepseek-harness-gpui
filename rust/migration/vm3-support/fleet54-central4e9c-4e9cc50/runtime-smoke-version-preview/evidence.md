# fleet54 central4e9c runtime-smoke-version-preview evidence

- Rendered at: `2026-11-29T12:05:20.346648Z`
- Lane: `runtime-smoke-version-preview`
- Candidate commit: `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057`
- Oracle commit/reference: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`
- Artifact directory: `/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet54-central4e9c-4e9cc50/runtime-smoke-version-preview`
- Final status: `fail`; defect count: `3`

## Scope and method

Validated fresh manifest-described binaries only: clean boot/paint, Preview Notice modal atomicity/content/dismissal, and `dsh --version` oracle behavior. Static comparison used exact `git show 4e9cc5011a648ce53bcf7f3de5bf58f6454b7057:path` source and the TypeScript/React oracle mechanically; fleet53 evidence was treated only as a prior baseline. No product source was edited, committed, pushed, or branch-switched.

Runtime serialization was mandatory: the driver used atomic `mkdir /tmp/dsh54-runtime-lock`, wrote owner/pid, held it through CLI and GUI interaction, killed the process tree, and then released it. Earlier attempts that used stale fleet53 harness preconditions are retained only as invalid harness evidence (`attempt1-note.txt`, `runtime-summary-attempt*.json`) and are not used for product conclusions.

## Binary freshness and timings

- Manifest candidate: `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057`; exact match: `True`
- Binary built at: `2026-11-29T11:33:17.537254+00:00`
- `dsh`: sha256 `694fafc98efc8008d6109e12cfacbee27c808d8d3ca8ed21ce19aa149c188c58`, size `59126688`, sha match `True`, size match `True`, mtime `2026-11-29T03:33:17.313430`
- `dsh-gpui`: sha256 `571c520073f6e8bc1aaa1321e83364e8793bad1cee06ce11ac979b7c0ac911c0`, size `59442784`, sha match `True`, size match `True`, mtime `2026-11-29T03:33:17.409582`
- Lock acquired at: `2026-11-29T12:02:26.202955Z`
- GUI launched at: `2026-11-29T12:02:26.277377Z`; backend ready detected at: `not within the initial 18 s poll; present in stderr before modal interaction`
- Settled modal screenshot at: `2026-11-29T12:02:49.983683Z`; final screenshot at: `2026-11-29T12:03:01.034686Z`; finished at: `2026-11-29T12:03:05.113333Z`
- Machine-readable detail: `binary-verification.json`, `runtime-timings.json`, `logs/runtime-actions.jsonl`.

## Exact oracle/static comparison

- Copy literals exact: `True` (`static-analysis.json`).
- Oracle refs: `packages/client/ui-settings-models/src/client/WelcomeNotice.tsx:52-75`, `locales.ts:168-171`, `OnboardingModal.tsx:26-50`, `useModalLayer.ts:73-95`, `Modal.module.css:55-57`.
- Rust refs: `rust/crates/client/ui-settings-models/src/units/u155c/welcome_view.rs:95-101,150-190,241-330`; `rust/apps/dsh-gpui/src/main.rs:8705,8847-8913,9389-9394,20957-20966`.
- Static reduced-motion mismatch: `rust_shell_hardcoded_false=True` at shell line `8705`.
- Static shell inert integration: `WelcomeNotice.is_visible()` use count `0`; shortcut modal still excludes the welcome notice.

## Runtime observations

- Backend ready within the driver's initial 18 s poll: `False`; `backend Ready` eventually present in stderr before modal interaction: `True`; process alive after interactions: `True`; panic in stderr: `False`; final exit: `-15`.
- Window metrics: `{'h': 820, 'w': 1280, 'x': 160, 'y': 190}`.
- Preview modal first detected in `screenshots/04w-03s-waiting-preview-modal.png` during the bounded readiness wait; the intermediate `04w-*` captures preserve boot timing.
- Primary Continue detection before scrolling: `{'detected': False}`
- Primary Continue detection after modal scroll: `{'candidate_count': 1, 'center_x': 849, 'center_y': 469, 'detected': True, 'max_fill_pixels': 120, 'rows': 36, 'x0': 802, 'x1': 897, 'y0': 452, 'y1': 487}`
- `04-settled-preview-modal.png`: mask-heuristic `True`, exact mask fraction `0.58328`, primary-fill fraction `0.000243`.
- `05-after-escape.png`: mask-heuristic `True`, exact mask fraction `0.58328`, primary-fill fraction `0.000243`.
- `06-after-backdrop-click.png`: mask-heuristic `True`, exact mask fraction `0.58328`, primary-fill fraction `0.000243`.
- `07-after-tab.png`: mask-heuristic `True`, exact mask fraction `0.58328`, primary-fill fraction `0.000243`.
- `08-after-enter.png`: mask-heuristic `True`, exact mask fraction `0.75044`, primary-fill fraction `0.000238`.
- `09-after-modal-scroll.png`: mask-heuristic `True`, exact mask fraction `0.75044`, primary-fill fraction `0.003634`.
- `10-after-continue-click.png`: mask-heuristic `False`, exact mask fraction `0.0`, primary-fill fraction `0.001144`.
- `11-after-composer-probe.png`: mask-heuristic `False`, exact mask fraction `0.0`, primary-fill fraction `0.001203`.

Visual inspection is part of the evidence: open `screenshots/00*` for first paint, `04w-*`/`04-settled-preview-modal.png` for initial modal completeness, `05`/`06` for implicit dismissal controls, `07`/`08` for keyboard behavior, `09`/`10` for scroll/click dismissal, and `11` for post-dismissal composer reachability.

Concrete visual observations from the final valid serialized run: `00a` paints a coherent shell/blank hero while the backend is still reconnecting; there is no black, torn, or partially composited window. `04-settled-preview-modal.png` is fully composited but ends after the first body paragraph, with neither the second paragraph nor Continue initially visible. `05`, `06`, and `07` are byte-identical to the settled modal capture, so Escape, backdrop click, and Tab caused no visible change. `08` keeps the modal mounted while the left sidebar collapses to the narrow rail, proving underlay keyboard activation. `09` shows the second paragraph and a black Continue button only after wheel scrolling. `10` shows the modal gone after the detected-coordinate mouse click, and `11` shows `preview dismissal probe` typed into the composer.

## Pass/fail matrix

| Check | Result | Evidence |
|---|---|---|
| manifest candidate exact | `pass` | candidate_match=True built_at=2026-11-29T11:33:17.537254+00:00 |
| binary sha256/size freshness | `pass` | binary-verification.json |
| runtime serialization lock discipline | `pass` | logs/lock-owner.txt |
| dsh --version exact oracle output | `pass` | exit=0 stdout='0.2.3-alpha.2\n' stderr='' |
| dsh -V exact oracle output | `pass` | exit=0 stdout='0.2.3-alpha.2\n' stderr='' |
| profile-shorthand launcher-position --version | `pass` | exit=0 stdout='0.2.3-alpha.2\n' stderr='' |
| --version does not load project .env | `pass` | exit=0 stdout='0.2.3-alpha.2\n' stderr='' |
| GPUI launch/no crash/backend ready | `pass` | backend_ready_within_initial_window=False backend_ready_eventually_in_stderr=True alive=True panic=False |
| window geometry | `pass` | window_metrics={'h': 820, 'w': 1280, 'x': 160, 'y': 190} |
| clean boot/first observable paint | `pass` | runtime-capture-analysis.json and screenshots/00*; visual inspection recorded in evidence.md |
| preview modal atomicity/compositing | `pass` | stable capture groups in runtime-capture-analysis.json; visual inspection recorded in evidence.md |
| preview copy exactness in source | `pass-static` | static-analysis.json copy_compare |
| preview modal initial content completeness | `fail (RSVP-001)` | settled_button_detected=False after_scroll=True |
| implicit dismissal blocked (Escape/backdrop) | `pass` | 05/06 modal presence=True,True byte-identical=False,False |
| keyboard containment/inert underlay | `fail (RSVP-002)` | modal_present_after_enter=True; hashes 04==07:False 04==08:False |
| positive acknowledgement/dismissal path | `pass-only-after-scroll-with-mouse` | after_scroll_button=True modal_present_after_click=False |
| reduced-motion modal behavior | `fail (RSVP-003)` | static exact oracle mismatch |
| runtime cleanup | `pass` | runtime_state_removed=True |

## Defects and fleet45/fleet53 disposition

### RSVP-001 — Preview notice initially clips the second paragraph and Continue button at the oracle default 1280x820 geometry

- Severity/classification: `high` / `residual`
- Expected: Oracle renders both newline-separated welcomeBody paragraphs and the primary Continue button inside a width min(600px,100%) card; at 1280x820 the complete notice is initially visible.
- Actual: Fresh exact-candidate settled capture has no detectable primary Continue button; the action/copy become detectable only after scrolling. Exact oracle literals are present in Rust, so this is a layout completeness defect rather than missing copy.
- Reproduction:
  1. Verify fresh manifest binary, acquire /tmp/dsh54-runtime-lock, seed ui-settings-general without welcomeNoticeVersion, launch dsh-gpui at the default 1280x820 geometry.
  1. Observe screenshots/04-settled-preview-modal.png before keyboard or scroll interaction.
- Evidence: `screenshots/04-settled-preview-modal.png, screenshots/09-after-modal-scroll.png, modal-button-detection.json, runtime-capture-analysis.json, static-analysis.json`
- Oracle refs: `packages/client/ui-settings-models/src/client/WelcomeNotice.tsx:57-75, packages/client/ui-settings-models/src/client/locales.ts:168-171, packages/client/ui-settings-models/src/client/OnboardingModal.module.css:1-14, packages/client/ui-settings-models/src/client/WelcomeNotice.module.css:22-35`
- Rust refs: `rust/crates/client/ui-settings-models/src/units/u155c/welcome_view.rs:241-293, rust/crates/client/ui-settings-models/src/units/u155c/copy.rs:316-325`

### RSVP-002 — Blocking preview modal does not hold keyboard focus/inert the underlay; Enter activates shell UI instead of completing Continue

- Severity/classification: `high` / `residual`
- Expected: Oracle OnboardingModal marks the application root inert and the modal layer owns Tab/Escape focus traversal, so keyboard interaction stays inside the blocking dialog and Enter/Space can activate Continue.
- Actual: Fresh exact-candidate runtime: after Tab/Enter the preview modal remains mounted. Enter changes shell chrome/underlay rather than acknowledgement; static exact source still has zero shell use of WelcomeNotice.is_visible(), and shortcut_modal omits the welcome notice.
- Reproduction:
  1. With the Preview Notice visible, press Tab and capture the result.
  1. Press Enter and capture the result; observe whether the modal remains and whether shell sidebar/underlay state changes.
- Evidence: `screenshots/07-after-tab.png, screenshots/08-after-enter.png, runtime-capture-analysis.json, modal-button-detection.json, rust-refs.txt, static-analysis.json`
- Oracle refs: `packages/client/ui-settings-models/src/client/OnboardingModal.tsx:26-50, packages/client/ui-primitives/src/useModalLayer.ts:73-95, packages/client/ui-settings-models/src/client/WelcomeNotice.tsx:59-75`
- Rust refs: `rust/crates/client/ui-settings-models/src/units/u155c/README.md:10, rust/crates/client/ui-settings-models/src/units/u155c/welcome_view.rs:95-101, rust/crates/client/ui-settings-models/src/units/u155c/welcome_view.rs:150-190, rust/apps/dsh-gpui/src/main.rs:9389-9394, rust/apps/dsh-gpui/src/main.rs:20957-20966`

### RSVP-003 — Reduced-motion users still get the preview notice opacity animation because the shell hardcodes reduce_motion=false

- Severity/classification: `medium` / `residual`
- Expected: Oracle ui-primitives Modal.module.css:55-57 removes mask/dialog animation under prefers-reduced-motion: reduce. The Rust unit integration contract requires the system reduced-motion setting.
- Actual: Exact candidate rust/apps/dsh-gpui/src/main.rs:8705 constructs WelcomeOverlay with reduce_motion: false unconditionally; welcome_view.rs:300-314 therefore always takes the opacity animation path.
- Reproduction:
  1. Enable the operating-system Reduce Motion preference.
  1. Launch an unacknowledged first-run profile and open the Preview Notice.
- Evidence: `rust-refs.txt, excerpts/rust-main-welcome-mount.txt, excerpts/rust-welcome-view-130-330.txt, excerpts/oracle-Modal-reduced-motion.css.txt, static-analysis.json`
- Oracle refs: `packages/client/ui-primitives/src/Modal.module.css:55-57`
- Rust refs: `rust/apps/dsh-gpui/src/main.rs:8705, rust/crates/client/ui-settings-models/src/units/u155c/welcome_view.rs:300-314, rust/crates/client/ui-settings-models/src/units/u155c/README.md:10`

Fleet disposition object: `{"RSVP-001": "residual", "RSVP-002": "residual", "RSVP-003": "residual", "RSVP-004": "fixed", "fixed_defects": ["RSVP-004"], "new_defects": []}`

## CLI version oracle

- `--version` argv `None`: exit `0`, stdout `'0.2.3-alpha.2\n'`, stderr `''`; expected exact stdout `'0.2.3-alpha.2\n'` and empty stderr.
- `profile-shorthand-version` argv `['custom', '--version']`: exit `0`, stdout `'0.2.3-alpha.2\n'`, stderr `''`; expected exact stdout `'0.2.3-alpha.2\n'` and empty stderr.
- `project-env-isolation` argv `['--version']`: exit `0`, stdout `'0.2.3-alpha.2\n'`, stderr `''`; expected exact stdout `'0.2.3-alpha.2\n'` and empty stderr.
- `short-V` argv `['-V']`: exit `0`, stdout `'0.2.3-alpha.2\n'`, stderr `''`; expected exact stdout `'0.2.3-alpha.2\n'` and empty stderr.

## Prior-candidate comparison caution

`prior-capture-comparison.json` mechanically compares hashes with fleet53 only as corroborating continuity evidence. It is not proof for central4e9c. Current-candidate screenshots/logs/static excerpts are authoritative.

## Cleanup

Runtime state removed: `True`. Lane-private temp scope is `/tmp/dsh54-runtime-smoke-version-preview`; helper `/tmp/dsh54-rsvp-find-window` was removed after use. No binaries, node_modules, payload caches, target directories, or extraction trees were copied into artifacts.
