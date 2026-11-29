# fleet53 runtime-smoke-version-preview — exact candidate evidence

Lane: `runtime-smoke-version-preview`  
Candidate: `6839679c8d6163bd9a392e397c242a1b385b661f`  
Result: **fail — 3 residual fleet45 defects; fleet45 RSVP-004 remains fixed; no new lane defect established**

## Freshness, serialization, and timestamps

| fact | value |
|---|---|
| manifest | `build-manifest-copy.json`, candidate exact, build exit 0 |
| binary built at | `2026-11-29T10:56:56.692688+00:00` |
| binary verification | `binary-verification.json`: `dsh` sha256 `b06e368e…0565f0`, size 59119360; `dsh-gpui` sha256 `c3c075d3…c23c8bed`, size 59335328; both exact |
| runtime lock | `/tmp/dsh53-runtime-lock`; owner `lane=runtime-smoke-version-preview`, pid `69613`, acquired `2026-11-29T11:09:14.275802Z` (`logs/lock-owner.txt`) |
| CLI probes | `2026-11-29T11:09:14.328181Z` through `11:09:14.346444Z` |
| GUI launch | pid `69703`, `2026-11-29T11:09:14.352061Z` |
| first pid-owned window capture | `2026-11-29T11:09:14.891320Z` (+0.539 s) |
| backend ready detected | `2026-11-29T11:09:16.337346Z` |
| settled modal capture | `2026-11-29T11:09:17.423423Z` |
| final interaction capture | `2026-11-29T11:09:28.256090Z` |
| cleanup | final child exit `-15` after SIGTERM; lane-private `/tmp/dsh53-runtime-smoke-version-preview` and `/tmp/dsh53-rsvp-find-window` removed; `runtime_state_removed=true` |

The lock was contended by other fleet53 lanes. This lane never removed or overwrote another owner; it acquired the mkdir lock only while free, wrote its owner/pid inside, held it for every `dsh`, `dsh-gpui`, GUI input, and measurement operation, killed its process tree, removed only its own lock entry, and released before another lane acquired the lock.

## Runtime matrix

Machine form: `pass-fail-matrix.json`.

| check | result | evidence |
|---|---|---|
| manifest candidate exact | pass | `build-manifest-copy.json` |
| binary sha256/size freshness | pass | `binary-verification.json`, `runtime-summary.json` |
| runtime serialization | pass | `logs/lock-owner.txt`, `logs/runtime-actions.jsonl` |
| `dsh --version` | pass | exit 0; stdout exactly `0.2.3-alpha.2\n`; stderr empty |
| `dsh -V` | pass | same exact output |
| `dsh custom --version` | pass | same exact launcher-version output |
| project `.env` isolation for `--version` | pass | cwd `.env` contained `PATH=/project-only-path`; output remained exact |
| GPUI launch/backend | pass | stderr exactly `backend Starting`/`backend Ready`; no panic; process alive through interactions |
| window geometry/chrome | pass | pid-owned window 1674 at x=160 y=190 w=1280 h=820 in every window capture |
| clean boot/first paint | pass | `00a-paint-early-aa.png` at +0.539 s is coherent; no blank frame, black/white flash, torn text, or partial layout |
| modal atomicity/compositing | pass | `00a` directly samples the oracle-style opacity fade with the card geometry and rendered content uniformly composited; `00b` onward is fully opaque/stable |
| copy exactness | pass-static | `static-analysis.json`: exact literal match for title/body/Continue/error |
| initial content completeness | **fail — RSVP-001** | `04-settled-preview-modal.png` clips paragraph 2 and Continue |
| implicit dismissal blocked | pass | Escape/backdrop captures are byte-identical to settled modal |
| keyboard containment/inert underlay | **fail — RSVP-002** | Enter collapses sidebar while modal remains |
| positive acknowledgement path | pass only after scroll/mouse | `09` reveals Continue; detected-coordinate click dismisses by `10` |
| reduced-motion behavior | **fail — RSVP-003** | `main.rs:8822` hardcodes `reduce_motion:false` |
| cleanup | pass | `runtime_state_removed=true` |

## Boot/paint and modal atomicity observations

- `00-paint-early-a.png` at +0.344 s is a full-screen fallback before the pid-owned window existed; all authoritative window evidence uses pid-owned captures.
- `00a-paint-early-aa.png` at +0.539 s is the first pid-owned 1280×820 capture. It catches the Preview Notice mid-fade. The card, title, visible copy, mask, sidebar, hero, composer, and window chrome are already in coherent final geometric positions (the scrollable content itself remains clipped as RSVP-001). The transparency is uniform oracle-style opacity compositing, not torn text, duplicated layers, a partially rasterized card, or a black/white flash.
- `00b-paint-early-ab.png` at +0.737 s is fully opaque and already byte-identical to the settled modal capture. `00b` through `07-after-tab.png` form one identical-capture group (`runtime-capture-analysis.json`).
- This is stronger compositing evidence than the prior lane because an intermediate alpha frame was directly sampled. It also confirms the normal-motion opacity path is active; reduced-motion behavior remains a static oracle mismatch.

## Defect details

### RSVP-001 — residual: preview notice clips second paragraph and Continue at 1280×820

Reproduction:

1. Use sha256-verified `/Users/devin/dsh-fleet53-runtime/dsh-gpui`.
2. Acquire the fleet lock, seed `ui-settings-general` without `welcomeNoticeVersion`, and disable later credential onboarding as `run_validation.py` does.
3. Launch in the seeded lane-private workspace and observe the first-run Preview Notice at 1280×820.

Observed in `screenshots/04-settled-preview-modal.png`: the card ends immediately after the first paragraph sentence `…will gradually stabilize over time.` The oracle's second paragraph (`We look forward to exploring…`) and primary `Continue` button are not visible. Captures `00b` through `07` are byte-identical, so this is stable layout rather than transient paint. `modal-button-detection.json` detects no primary button in the settled capture.

After wheel-scrolling inside the modal, `screenshots/09-after-modal-scroll.png` shows the second paragraph and `Continue`; the detector finds the button at x 802–897/y 452–487 within the window capture. Thus the copy exists in the scrollable content but is outside the initially visible card content.

This is not a copy drift: mechanical comparison shows exact English title/body/Continue/error literals match the oracle. Oracle `WelcomeNotice.tsx:57-75` renders all `\n\n`-split paragraphs and the primary button. Rust `welcome_view.rs:272-293` also renders the same structure, but the GPUI layout outcome clips it initially.

Corroboration, not a substitute for current evidence: `prior-capture-comparison.json` shows the current settled/modal interaction captures are byte-identical to fleet52 for the same seeded scenario. The implementation blobs for `welcome_view.rs` and `copy.rs` are byte-identical across fleet45, fleet52, and candidate (`static-continuity.json`).

### RSVP-002 — residual: blocking modal keyboard isolation fails; Enter operates the sidebar

Reproduction:

1. With the clipped modal visible, press Tab.
2. `screenshots/07-after-tab.png` is byte-identical to the settled modal: no scroll to Continue and no visible keyboard containment change.
3. Press Enter.
4. `screenshots/08-after-enter.png` shows the underlay sidebar collapsed from the expanded workspace sidebar to the narrow icon rail while the Preview Notice remains open. Continue was not activated.
5. Wheel-scroll and click the detected Continue button: `09` reveals it and `10` shows the modal dismissed. Therefore the defect is not total absence of a mouse dismissal path; it is broken keyboard containment/inert underlay plus initial invisibility of the action.

Oracle expectation: `OnboardingModal.tsx:26-50` marks the application root inert; `useModalLayer.ts:73-95` owns Escape/Tab focus traversal; `WelcomeNotice.tsx:65-75` activates Continue. The Rust integration contract itself says to keep the underlay inert and restore focus (`u155c/README.md:10`).

Exact-candidate Rust evidence: `welcome_view.rs:95-101` exposes `is_visible()` specifically so the shell can make the background inert, but `main.rs` has zero uses (`static-analysis.json modal_behavior.rust_shell_is_visible_use_count=0`). `main.rs:9506-9511` treats only account/settings overlays as shortcut-modals, and `main.rs:20959-20968` appends the welcome entity as another root child rather than establishing shell-wide inert behavior.

### RSVP-003 — residual: reduced-motion preference is ignored

Oracle `packages/client/ui-primitives/src/Modal.module.css:55-57` disables mask/dialog animation under `prefers-reduced-motion: reduce`. The Rust integration contract requires the system reduced-motion setting (`u155c/README.md:10`).

Exact candidate evidence:

- `rust/apps/dsh-gpui/src/main.rs:8822` constructs `WelcomeOverlay` with `reduce_motion: false` unconditionally.
- `rust/crates/client/ui-settings-models/src/units/u155c/welcome_view.rs:300-314` therefore always applies the enter opacity animation.
- Runtime `00a-paint-early-aa.png` confirms that the normal opacity path is active in this environment, though the reduced-motion mismatch is established statically without needing to toggle macOS settings.

Reproduction: enable macOS Reduce Motion, launch an unacknowledged first-run profile, and observe the notice enter. Expected no opacity animation; actual hardcoded animation path.

### fleet45 RSVP-004 — fixed: `dsh --version` oracle behavior

Exact commands were run while holding the runtime lock. Machine records: `runtime-summary.json` and `logs/dsh-version*`.

| invocation | exit | stdout bytes interpreted as text | stderr |
|---|---:|---|---|
| `/Users/devin/dsh-fleet53-runtime/dsh --version` | 0 | `0.2.3-alpha.2\n` | empty |
| `/Users/devin/dsh-fleet53-runtime/dsh -V` | 0 | `0.2.3-alpha.2\n` | empty |
| `/Users/devin/dsh-fleet53-runtime/dsh custom --version` | 0 | `0.2.3-alpha.2\n` | empty |
| `/Users/devin/dsh-fleet53-runtime/dsh --version` from a cwd containing `.env` with `PATH=/project-only-path` | 0 | `0.2.3-alpha.2\n` | empty |

Oracle chain: `apps/cli/src/bin.ts:27-29` obtains `getDshRuntimeVersion()` and passes it to `parseDshArgs`; `apps/cli/src/args.ts:146-155` registers `.version(version, '-V, --version')`; `packages/boot/app-boot/src/plugin-compatibility.ts:44-48` reads the runtime package version; `packages/boot/app-boot/package.json:4` is `0.2.3-alpha.2`. The oracle built-bin test at `apps/cli/tests/built-bin.e2e.ts:644-652` requires no project `.env` load for `--version`, and `apps/cli/tests/args.spec.ts:92-96` distinguishes launcher-position version flags from app-forwarded flags.

Rust exact-candidate implementation: shipped `rust/apps/dsh/src/config.rs:272` parses `-V/--version` in launcher position; `rust/apps/dsh/src/main.rs:48-50` prints the version and returns success; `rust/crates/boot/app-boot/src/units/u093a/compatibility.rs:184-188` defaults to exactly `0.2.3-alpha.2`. Static parser inspection also preserves the first-unrecognized-token app boundary at `config.rs:277-280`. This validates the fleet45 RSVP-004 fix at the current candidate.

## fleet45 disposition

| fleet45 finding | fleet53 classification | rationale |
|---|---|---|
| RSVP-001 clipped notice/no visible acknowledge path | **residual** | exact visual clipping reproduced at 6839679c |
| RSVP-002 modal keyboard isolation failure | **residual** | same Tab no-op and Enter sidebar collapse reproduced |
| RSVP-003 reduced motion ignored | **residual** | same hardcoded `reduce_motion:false` exact static mismatch |
| RSVP-004 `dsh --version` exit 1 | **fixed** | exact exit/output behavior now passes all probes |
| older partial-alpha compositing concern | **stale / not a defect** | oracle intentionally uses a 200 ms opacity enter; current direct mid-fade capture is coherent and uniform |
| new fleet53 defects | **none established** | boot, backend readiness, implicit dismissal, mouse dismissal after scroll, cleanup all passed |

## Exact source comparison

See `evidence-static.md`, `static-analysis.json`, `static-continuity.json`, `rust-refs.txt`, `oracle-refs.txt`, and `excerpts/`. All Rust inspection used `git show 6839679c8d6163bd9a392e397c242a1b385b661f:<path>` without switching branches. Oracle HEAD was `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.

## Commands, artifacts, and cleanup discipline

- Exact command inventory: `commands.txt`.
- Driver copied for reproducibility: `run_validation.py`, `macgui.py`, `find-window.swift`.
- Post-processors: `analyze_runtime.py`, `compare_prior.py`.
- Machine evidence: `result.json`, `defects.json`, `pass-fail-matrix.json`, `runtime-summary.json`, `runtime-capture-analysis.json`, `runtime-timings.json`, `modal-button-detection.json`, `binary-verification.json`, `prior-capture-comparison.json`.
- No product source files were edited; no commits, pushes, PRs, branch switches, cargo builds, broad test suites, dependency installs, or extra worktrees. The only compilation was the tiny temporary Swift window locator under `/tmp`, removed by the driver. No binaries, `node_modules`, payload caches, extraction trees, target dirs, or isolated-home payload state were copied into this artifact.
