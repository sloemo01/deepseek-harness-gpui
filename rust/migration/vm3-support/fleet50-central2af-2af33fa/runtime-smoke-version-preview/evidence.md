# fleet50 runtime-smoke-version-preview evidence

Lane: `runtime-smoke-version-preview`  
Exact central candidate: `2af33fae601a4cfcadca2582fa313f4737286564`  
TypeScript oracle HEAD: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Final status: **fail** — 3 residual defects; fleet45 `dsh --version` defect is fixed.

## Freshness, serialization, and timestamps

| item | evidence |
|---|---|
| manifest | `build-manifest-copy.json`; exact `candidate_commit`; `built_at=2026-11-29T08:54:13.563823+00:00` |
| `dsh` | sha256 `d2f7da81d0f264f50e8178990d841dba2b2f0a37f4696bedb2e5aa564042a370`, size 57,361,360, exact match |
| `dsh-gpui` | sha256 `80f54590a62bf7b1de56a4bc7c7ec55eb0a0d49597e6c73cc76faaa569e3f08f`, size 59,251,584, exact match |
| CLI probe | `2026-11-29T09:01:51.108376Z`, under `/tmp/dsh50-runtime-lock` |
| GPUI launch | `2026-11-29T09:01:51.118190Z`, pid 54220, under the same lock |
| first pid-owned window capture | `2026-11-29T09:01:51.613651Z` (+0.495 s), window id 925 |
| settled modal capture | `2026-11-29T09:01:54.201739Z` |
| final interaction capture | `2026-11-29T09:02:02.505127Z` |
| backend stderr | exactly `backend Starting` then `backend Ready`; ready by `09:01:53.128677Z`; no panic |
| cleanup | final child exit -15 after SIGTERM; lane-private `/tmp/dsh50-runtime-smoke-version-preview` removed; `runtime_state_removed=true` |

The lane initially waited because many fleet50 lanes were serialized on the shared mkdir lock. `logs/lock-observation.txt` records observed ownership transitions. This lane never stole the lock; it acquired it by mkdir in `run_validation.py`, wrote owner/pid, held it for CLI+GUI measurement, killed its process tree, removed runtime state, then released it.

## Pass/fail matrix

Canonical machine-readable matrix: `pass-fail-matrix.json`.

| check | result | evidence |
|---|---|---|
| manifest candidate exact | pass | exact commit and built_at above |
| binary sha256/size/mtime freshness | pass | `binary-verification.json`, `runtime-summary.json` |
| runtime serialization lock discipline | pass | lock held only during measurement; cleaned up |
| GPUI launch/no crash/backend ready | pass | pid 54220, backend ready, no panic, alive through interactions |
| window geometry/macOS chrome | pass | every pid-owned capture is 1280×820 at x=160,y=190 |
| clean boot/first observable paint | pass | first pid-owned `00a` is fully composed; no blank/torn/garbled frame |
| preview modal atomicity/compositing | pass with sampling caveat | `00a` no modal, `00b` coherent mid-fade, `00c` stable final pixels; matches normal opacity-enter behavior |
| preview copy exactness in source | pass-static | all title/body/Continue/error literals exact in `static-analysis.json` |
| preview modal initial content completeness | **fail RSVP-001** | second paragraph and Continue clipped |
| implicit dismissal blocked | pass | Escape and backdrop captures byte-identical to settled modal |
| keyboard containment/inert underlay | **fail RSVP-002** | Enter mutates sidebar under modal |
| positive acknowledgement/dismissal path | **fail** | hidden Continue cannot be activated; Enter/click/probe do not dismiss |
| normal enter-motion parity | pass | coherent sampled fade; no torn composite |
| reduced-motion behavior | **fail RSVP-003** | shell hardcodes `reduce_motion:false` |
| `dsh --version` oracle behavior | pass | exit 0, stdout exactly `0.2.3-alpha.2\n`, stderr empty |

## Boot/paint and modal atomicity observations

- `00-paint-early-a.png` is only a pre-window full-screen fallback.
- `00a-paint-early-aa.png` at +0.495 s is the first pid-owned window capture: shell, sidebar, hero, composer, window chrome, and text are fully composed; no blank frame or torn text.
- `00b-paint-early-ab.png` at +0.709 s samples the modal/mask opacity entrance. It is translucent but coherent, not a torn or partial-card composite.
- `00c-paint-early-ac.png` at +0.931 s reaches the same stable pixels as `01` through `07` (`runtime-capture-analysis.json`). Thus normal-motion compositing is acceptable. The delayed/animated appearance itself matches the oracle's normal 200 ms opacity-enter design; reduced-motion divergence is tracked separately as RSVP-003.

## Defects

### RSVP-001 — residual: preview notice clips second paragraph and Continue at 1280×820

Reproduction:

1. Verify `/Users/devin/dsh-fleet50-runtime/dsh-gpui` against `build-manifest.json` sha256/size/mtime.
2. Acquire `/tmp/dsh50-runtime-lock`; seed `ui-settings-general` without `welcomeNoticeVersion` and disable later credential onboarding as `run_validation.py` does.
3. Launch `/Users/devin/dsh-fleet50-runtime/dsh-gpui` and observe the first-run Preview Notice at 1280×820.

Observed in `screenshots/00c-paint-early-ac.png` and `screenshots/04-settled-preview-modal.png`: the card ends immediately after the first paragraph sentence “…will gradually stabilize over time.” The oracle's second paragraph (`We look forward to exploring…`) and primary `Continue` button are not visible. Captures `00c`, `01`, `02`, `03`, `04`, `05`, `06`, and `07` are byte-identical, so this is stable layout, not a transient capture.

This is not missing copy: mechanical comparison in `static-analysis.json` shows exact title/body/Continue/error literals, and Rust splits on `\n\n`. Relevant exact refs: oracle `WelcomeNotice.tsx:57-75`, `locales.ts:168-170`, `OnboardingModal.module.css:1-33`, `WelcomeNotice.module.css:22-35`; Rust `welcome_view.rs:241-293`, `copy.rs:316-325`.

Fleet45 overlap: **residual**. `welcome_view.rs` and `copy.rs` are byte-identical to fleet45/fleet48; central main integration changed, but fresh runtime reproduced the same clipping.

### RSVP-002 — residual: modal keyboard isolation/inert-underlay failure

Reproduction:

1. With the clipped Preview Notice visible, press Tab.
2. Press Enter.
3. Compare `screenshots/07-after-tab.png` and `screenshots/08-after-enter.png`.

Observed: Escape/backdrop/Tab leave pixels unchanged, but Enter changes the underlay: the expanded sidebar collapses to the narrow rail while the Preview Notice remains mounted. The hidden Continue control is not activated. The estimated Continue click and composer probe then produce byte-identical screenshots `08`, `09`, and `10`; no acknowledgement or dismissal occurs.

Exact mechanical source evidence is stronger than fleet45:

- `welcome_view.rs:95-100` exposes `is_visible()`, but exact shell source has no direct consumer to make the underlay inert.
- `main.rs:9333-9338` `shortcut_modal` still reports only account/settings overlays, not welcome.
- `main.rs:21001-21062` binds global `tab`/`shift-tab` focus actions and `escape` close-drawer action.
- gpui 0.2.2 `window.rs:3834-3848` dispatches matched key actions before bubble `on_key_down` listeners; `window.rs:4056-4060` stops propagation for handled actions; `div.rs:571-577` and `994-999` define `.occlude()` as mouse-only.
- Therefore the overlay bubble handler at `welcome_view.rs:327` cannot own modal keyboard traversal even though mouse occlusion works.

Oracle refs: `OnboardingModal.tsx:26-50` sets the app root inert; `useModalLayer.ts:37-110` traps Tab/Escape; `WelcomeNotice.tsx:59-75` owns Continue keyboard activation.

Fleet45 overlap: **residual**. Fresh exact runtime reproduced underlay activation at candidate `2af33fae`.

### RSVP-003 — residual: reduced-motion preference ignored

Exact candidate `rust/apps/dsh-gpui/src/main.rs:8651` hardcodes `reduce_motion: false`; `welcome_view.rs:300-314` therefore always takes the opacity-animation path. Oracle `packages/client/ui-primitives/src/Modal.module.css:55-57` removes mask/dialog animation under `prefers-reduced-motion: reduce`. The integration contract in `u155c/README.md:10` explicitly says to supply the system reduced-motion setting.

Fleet45 overlap: **residual** static oracle mismatch. This lane did not toggle the OS preference at runtime; the hardcoded false makes the mismatch mechanically decisive.

## Fixed since fleet45

### RSVP-004 — fixed: `dsh --version` oracle behavior

At `2026-11-29T09:01:51.108376Z`, while holding the runtime lock, `/Users/devin/dsh-fleet50-runtime/dsh --version` exited `0`, wrote exactly `0.2.3-alpha.2\n` to stdout, and wrote empty stderr (`logs/dsh-version.stdout`, `logs/dsh-version.stderr`, `runtime-summary.json`).

Oracle chain: `apps/cli/src/bin.ts:27-29`, `apps/cli/src/args.ts:154`, `packages/boot/app-boot/package.json:4`. Exact Rust candidate support is now in the shipped `dsh` path: `rust/apps/dsh/src/config.rs:272` parses launcher-position `-V`/`--version`; `rust/apps/dsh/src/main.rs:48-50` prints `dsh_runtime_version()`; `compatibility.rs:184-188` defaults exactly to `0.2.3-alpha.2`.

Fleet45 overlap: **fixed**.

## Artifact and cleanup discipline

No product source files were edited; no commits, pushes, PRs, branch switches, cargo builds, broad test suites, dependency installs, or extra worktrees. Static source reads used exact `git show 2af33fae...:<path>` blobs. The only compilation was the tiny temporary Swift window-locator helper under `/tmp`, removed by the driver. No binaries, `node_modules`, payload caches, extraction trees, target dirs, or isolated-home payload state were copied here. Lane-private runtime state was removed.
