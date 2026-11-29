# fleet45 runtime-smoke-version-preview evidence

Lane: `runtime-smoke-version-preview`  
Exact candidate: `94dca89161d346718661593dcac0d0b06be36273` (`devin/vm3-central6eebbc-ui-validation`; manifest central `028c2cb85`)  
TypeScript oracle: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Verdict: **FAIL — 4 defects, all fleet44 findings residual; no relevant fleet44 defect was fixed and no new lane defect was found.**

## Binary freshness, serialization, and timestamps

| fact | exact value |
|---|---|
| manifest | `build-manifest-copy.json`; candidate exact match true; `built_at=2026-11-29T06:01:22.763363+00:00` |
| `dsh` | sha256 `e3ab2e75bf9c8fe9a5e3835c134476f0238ec1ceb3d524620738c95bd363f73e`; size 59,586,688; exact manifest match |
| `dsh-gpui` | sha256 `5311fb821a3df62232ba7e1f7a9a9fd6367cd1ceb189e460af456ce3c76c9c8f`; size 58,362,464; exact manifest match |
| runtime lock | `/tmp/dsh45-runtime-lock`; atomic mkdir acquired by this lane as owner `runtime-smoke-version-preview`, pid 47474, at `2026-11-29T06:18:50.573090Z`; released after process-tree and temp cleanup (`logs/lock-observation.txt`) |
| CLI probe | `2026-11-29T06:18:50.641339Z` |
| GPUI launch | `2026-11-29T06:18:50.656679Z`, pid 48679 |
| backend stderr | exactly `backend Starting` then `backend Ready`; ready detected `2026-11-29T06:18:53.887297Z`; no panic |
| first pid-owned window capture | `2026-11-29T06:18:52.221005Z` (+1.564 s after launch), window id 415 |
| settled modal capture | `2026-11-29T06:18:54.969493Z` |
| final interaction capture | `2026-11-29T06:19:03.616607Z` |
| cleanup | final child exit -15 after SIGTERM; lane-private `/tmp/dsh45-runtime-smoke-version-preview` and `/tmp/dsh45-rsvp-find-window` removed; `runtime_state_removed=true` |

The lock was contended by other fleet lanes for several minutes. This lane never removed or overwrote another owner; `logs/driver-wrapper*.log` and `logs/lock-observation.txt` document the wait/acquisition. Every `dsh`, `dsh-gpui`, GUI input, and measurement operation occurred only after acquisition.

## Runtime matrix

| check | result | evidence |
|---|---|---|
| manifest candidate exact | pass | build-manifest-copy.json candidate_commit=94dca89161d346718661593dcac0d0b06be36273; built_at=2026-11-29T06:01:22.763363+00:00 |
| binary sha256/size/mtime freshness | pass | binary-verification.json and runtime-summary.json: both sha256 and sizes exact |
| runtime serialization lock discipline | pass | logs/lock-observation.txt; owner lane=runtime-smoke-version-preview pid=47474 acquired=2026-11-29T06:18:50.573090Z; released after cleanup |
| GPUI launch/no crash/backend ready | pass | pid 48679 launched 2026-11-29T06:18:50.656679Z; stderr exactly backend Starting/Ready; process alive through interactions; no panic |
| window geometry and macOS chrome | pass | pid-owned window 415 x=160 y=190 w=1280 h=820 in every window capture; screenshots show traffic lights and sidebar vibrancy |
| clean boot/first observable paint | pass | first pid-owned capture 00a at +1.564s is fully composed; 00a/00b/00c show progressive data/modal appearance with no blank frame, torn text, partial-alpha overlap, or garbled compositing |
| preview modal atomicity/compositing | pass-with-sampling-caveat | 00b (+1.849s) has no modal; 00c (+2.126s) has a fully composed opaque modal byte-identical through 06. The oracle 200ms fade can fit inside the 277ms sampling gap, so intermediate alpha compositing was not directly sampled. |
| preview copy exactness in source | pass-static | static-analysis.json copy_compare exact_literal_match=true for title/body/Continue/error |
| preview modal initial content completeness | fail (RSVP-001) | screenshots/00c-paint-early-ac.png and 04-settled-preview-modal.png clip second paragraph and Continue |
| implicit dismissal blocked (Escape/backdrop) | pass | 05-after-escape.png and 06-after-backdrop-click.png are byte-identical to settled modal; runtime-capture-analysis.json implicit_dismissal_static=true |
| keyboard containment/inert underlay | fail (RSVP-002) | 07-after-tab.png focuses sidebar toggle; 08-after-enter.png collapses sidebar while modal remains |
| positive acknowledgement/dismissal path | fail | Continue not visible; Enter activates sidebar; 08/09/10 byte-identical after Enter/click/composer probe |
| normal enter-motion oracle parity | pass-static-not-compositing-proven | oracle and Rust both specify 200ms cubic-bezier opacity enter; no partial-alpha garbling observed in available captures |
| reduced-motion modal behavior | fail (RSVP-003) | static exact oracle mismatch: main.rs:8400 hardcodes reduce_motion=false |
| dsh --version oracle behavior | fail (RSVP-004) | exit 1, empty stdout, --profile required stderr at 2026-11-29T06:18:50.641339Z |

## Boot/paint and modal atomicity observations

The dense first-paint series was added for fleet45 rather than copied from fleet44:

- `00-paint-early-a.png` at +1.212 s was a full-screen fallback before the pid-owned window existed.
- `00a-paint-early-aa.png` at +1.564 s is the first pid-owned 1280×820 window capture. It is fully composed: sidebar, hero, composer, window chrome, and text are intact; no blank frame, torn text, or partial-alpha overlap.
- `00b-paint-early-ab.png` at +1.849 s remains fully composed while workspace data has populated; still no modal.
- `00c-paint-early-ac.png` at +2.126 s shows the Preview Notice fully composed and already in the same pixels as the settled capture. `00c` through `06` are byte-identical until Tab (`runtime-capture-analysis.json`).

The oracle normal modal enter animation is 200 ms. The 277 ms sampling gap between `00b` and `00c` is wide enough for that animation to complete unobserved, so intermediate alpha compositing is not directly proven. Within the captured frames there is no garbled composite, torn overlap, black/white flash, or non-atomic partial card. This keeps the fleet44 compositing reclassification: the older fleet40 premise that the oracle has no enter animation remains stale/incorrect; the oracle does animate, and the Rust normal-motion constants match.

## Defect details

### RSVP-001 — residual: preview notice clips second paragraph and Continue at 1280×820

Reproduction:

1. Use the sha256-verified `/Users/devin/dsh-fleet45-runtime/dsh-gpui`.
2. Launch with unacknowledged `ui-settings-general.welcomeNoticeVersion`; the driver seeds that namespace with an empty object and disables later credential onboarding so the preview step is isolated.
3. Observe the default 1280×820 first-run window.

Observed in `screenshots/00c-paint-early-ac.png` and `screenshots/04-settled-preview-modal.png`: the card ends immediately after the first paragraph sentence `…will gradually stabilize over time.` The second oracle paragraph (`We look forward to exploring…`) and the primary `Continue` button are not visible. Captures `00c`, `01`, `02`, `03`, `04`, `05`, and `06` are byte-identical, so this is stable layout rather than a transient capture.

The defect is not missing copy: mechanical comparison shows the exact English title/body/Continue/error literals match the oracle, and Rust splits `body.split("\n\n")`. It is the GPUI layout constraint/scroll sizing outcome.

Fleet44 classification: **residual**. `welcome_view.rs` and `copy.rs` are byte-identical between the fleet44 candidate and this exact candidate; central028's changes are additive elsewhere and runtime reproduced the same visual clipping.

### RSVP-002 — residual: blocking modal keyboard isolation fails; Tab/Enter operate the sidebar

Reproduction:

1. With the modal visible as above, press Tab.
2. `screenshots/07-after-tab.png`: the focus ring appears around the underlay sidebar toggle at the top-left window strip, not inside the modal; the modal does not scroll to Continue.
3. Press Enter.
4. `screenshots/08-after-enter.png`: the sidebar collapses to the narrow icon rail while the Preview Notice remains open. The hidden Continue button is not activated.
5. The estimated Continue-coordinate click and composer probe do not dismiss or reach the composer: `08`, `09`, and `10` are byte-identical.

Oracle expectation: `OnboardingModal.tsx:26-50` marks the application root inert; `useModalLayer.ts:37-110` owns Tab/Escape and focus lifetime; `WelcomeNotice.tsx:65-73` activates Continue. Keyboard input must not operate sidebar chrome while the blocking notice is visible.

Rust exact-candidate evidence: `welcome_view.rs:26-28` states the shell must keep the application root inert, and `welcome_view.rs:95-100` exposes `is_visible()` for that purpose. Exact-candidate `git grep` finds no shell call to `is_visible()`; `main.rs:20877-20885` merely appends the welcome entity as another root child (`excerpts/rust-welcome-inert-integration-grep.txt`). Runtime proves the intended local key handler does not contain focus.

Fleet44 classification: **residual**. The focus/key implementation is byte-identical and the same underlay activation was reproduced.

### RSVP-003 — residual: reduced-motion preference is ignored

Oracle `packages/client/ui-primitives/src/Modal.module.css:55-57` disables mask/dialog animation under `prefers-reduced-motion: reduce`.

Exact candidate Rust:

- `rust/apps/dsh-gpui/src/main.rs:8400` constructs `WelcomeOverlay` with `reduce_motion: false` unconditionally.
- `rust/crates/client/ui-settings-models/src/units/u155c/welcome_view.rs:300-314` therefore always applies the enter opacity animation.

Reproduction: enable macOS Reduce Motion, launch an unacknowledged first-run profile, and observe the notice enter. Expected no opacity animation; actual hardcoded animation path. This is a mechanical static oracle mismatch; no runtime OS toggle is needed to establish it. Fleet44 classification: **residual**.

### RSVP-004 — residual: `dsh --version` violates oracle behavior

Runtime probe exact command:

```sh
/Users/devin/dsh-fleet45-runtime/dsh --version
```

Observed at `2026-11-29T06:18:50.641339Z` while holding the runtime lock:

- exit code `1`
- stdout empty (`logs/dsh-version.stdout`)
- stderr (`logs/dsh-version.stderr`):

```text
Error: --profile <name> is required
Usage: dsh [--profile] <name> [--patch <file>] [app-args...]
       dsh plugin --profile <name> <pnpm-args...>
       dsh desktop-host [<runtime-dir> <project-dir>]
```

Oracle chain: `apps/cli/src/bin.ts:27-29` obtains `getDshRuntimeVersion()` and passes it to `parseDshArgs`; `apps/cli/src/args.ts:146-155` registers `.version(version, '-V, --version', 'output the version number')`; `packages/boot/app-boot/src/plugin-compatibility.ts:44-48` reads package version; `packages/boot/app-boot/package.json:4` is `0.2.3-alpha.2`. Expected exit `0`, stdout exactly `0.2.3-alpha.2\n`.

Rust cause: the shipped binary is `rust/apps/dsh` (`rust/apps/dsh/Cargo.toml:1-10`). `rust/apps/dsh/src/config.rs:71-103` has no `-V`/`--version` arm and falls through to `--profile <name> is required`; `rust/apps/dsh/src/main.rs:25-49` has no version dispatch. `rust/apps/cli/src/units/u019a/args.rs` contains correct parsing, but `rust/apps/cli/Cargo.toml` defines library package `dsh-app-cli`, not the shipped `dsh` entrypoint. Fleet44 classification: **residual**.

## fleet44 disposition

| fleet44 finding | fleet45 classification | rationale |
|---|---|---|
| RSVP-001 clipped notice/no acknowledge path | **residual** | exact visual clipping reproduced; implementation byte-identical |
| RSVP-002 modal keyboard isolation failure | **residual** | same Tab focus ring and Enter sidebar collapse reproduced |
| RSVP-003 reduced motion ignored | **residual** | same hardcoded `reduce_motion:false` exact static mismatch |
| RSVP-004 `dsh --version` exit 1 | **residual** | same runtime exit/output reproduced |
| fleet40 partial-alpha compositing concern carried through fleet44 | **stale / not reproduced** | oracle intentionally has a 200ms opacity animation; available exact-candidate captures show no garbled partial-alpha composite, though the fade interval itself fell inside a sampling gap |

## Exact commands and artifacts

- Exact commands are in `commands.txt`.
- Machine runtime summary: `runtime-summary.json`.
- Capture grouping/hashes: `runtime-capture-analysis.json`.
- Machine matrix: `pass-fail-matrix.json`.
- Machine defects/final result: `defects.json`, `result.json`.
- Exact source excerpts: `excerpts/`.
- GUI driver copied into this artifact for reproducibility: `run_validation.py`, `macgui.py`, `find-window.swift`.

## Artifact and cleanup discipline

Final artifact size is about 3.7 MB. No product source files were edited; no commits, pushes, PRs, branch switches, cargo builds, broad test suites, dependency installs, or extra worktrees. The only compilation was the tiny temporary Swift window-locator helper under `/tmp`, removed by the driver. No binaries, `node_modules`, payload caches, extraction trees, target dirs, or isolated-home payload state were copied here. Lane-private runtime state was removed. The large `00-paint-early-a.png` is a screenshot artifact (not copied runtime state) and documents the pre-window full-screen fallback; all pid-owned window evidence uses small window captures.

---

# Static oracle comparison — exact candidate

Candidate: `94dca89161d346718661593dcac0d0b06be36273`. Its parents are exactly the fleet44 candidate `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1` and visual-parity merge `028c2cb85b1ba5c96cf2d330b1a6189f4fbe397d` (`commit-metadata.txt`). All Rust source inspection used `git show 94dca89161d346718661593dcac0d0b06be36273:<path>` without switching branches. TypeScript oracle HEAD: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.

## Mechanical drift check against fleet44

`static-analysis.json` records SHA-256 hashes of exact candidate files:

- `rust/apps/dsh/src/config.rs`: byte-identical to fleet44 candidate.
- `rust/apps/cli/src/units/u019a/args.rs`: byte-identical.
- `rust/crates/client/ui-settings-models/src/units/u155c/welcome_view.rs`: byte-identical.
- `rust/crates/client/ui-settings-models/src/units/u155c/copy.rs`: byte-identical.
- `rust/apps/dsh-gpui/src/main.rs` and `rust/crates/client/ui-core/src/layout/metrics.rs` changed, but their zero-context diff contains only additions (zero deletion lines). The additions are model-picker and empty/error-state support, not welcome layout/focus/version logic.
- `rust/Cargo.lock` has only six dependency-name additions; no GPUI dependency/version changed (`excerpts/cargo-lock-fleet44-to-fleet45.diff`).

Therefore the visual parity merge did not mechanically alter the implementation paths implicated by fleet44 RSVP-001 through RSVP-004.

## Copy/content oracle match

Machine comparison in `static-analysis.json` shows exact literal matches for English `welcomeTitle`, `welcomeBody` (including the embedded `\n\n` paragraph separator), `welcomeContinue`, and `welcomeError`.

Oracle refs:

- `packages/client/ui-settings-models/src/client/locales.ts:168-170` — Preview Notice title/body/Continue copy.
- `packages/client/ui-settings-models/src/client/WelcomeNotice.tsx:57-75` — split body on `\n\n`, render every paragraph, then render primary Continue.
- `packages/client/ui-settings-models/src/client/OnboardingModal.module.css:1-33` — width `min(600px,100%)`, max-height 100%, padded content.
- `packages/client/ui-settings-models/src/client/WelcomeNotice.module.css:22-35` — right-aligned 120 px-minimum primary action.

Rust refs:

- `rust/crates/client/ui-settings-models/src/units/u155c/copy.rs:316-325` — exact copy.
- `rust/crates/client/ui-settings-models/src/units/u155c/welcome_view.rs:241-293` — card max width 600, scroll container, paragraph split, primary button min width 120.

The source copy/render structure is present; the fleet44 defect concerns the GPUI layout/viewport result, not absent copy.

## Modal isolation oracle

Oracle refs:

- `packages/client/ui-settings-models/src/client/OnboardingModal.tsx:26-50` — application root is made inert and title can receive initial focus.
- `packages/client/ui-primitives/src/useModalLayer.ts:37-110` — top modal owns Tab/Escape, wraps focus within the dialog, and restores prior focus.
- `packages/client/ui-primitives/src/Modal.tsx:50-72` — body-portaled `role="dialog" aria-modal="true"` layer; backdrop/Escape route to the supplied close callback. `OnboardingModal` supplies a no-op close callback for implicit dismissal.

Rust refs:

- `rust/crates/client/ui-settings-models/src/units/u155c/welcome_view.rs:110-190` — intended focus save/title focus, Tab focuses the button, Enter/Space activates only when focused, Escape is prevented.
- `rust/crates/client/ui-settings-models/src/units/u155c/welcome_view.rs:316-330` — overlay uses `.occlude()` and `.on_key_down(...)`.
- `rust/apps/dsh-gpui/src/main.rs:20877-20885` — the welcome entity is merely appended as another root child; no root-wide inert/disabling equivalent appears at the mount point. `welcome_view.rs:95-100` explicitly exposes `is_visible()` so the shell can make the background inert, but exact-candidate `git grep` finds no shell call to it (`excerpts/rust-welcome-inert-integration-grep.txt`).

## Motion oracle

Oracle `packages/client/ui-primitives/src/Modal.module.css:29-57` uses a normal 200 ms opacity enter animation and disables it under `@media (prefers-reduced-motion: reduce)`.

Rust matches normal motion constants (`rust/crates/client/ui-core/src/layout/metrics.rs:1-31`; `welcome_view.rs:300-314`) but the shell hardcodes `reduce_motion: false` at `rust/apps/dsh-gpui/src/main.rs:8400`. Thus reduced-motion users still receive the animation. This is a mechanical static oracle mismatch independent of runtime OS setting.

## `dsh --version` oracle

Oracle chain:

- `apps/cli/src/bin.ts:27-29` — obtains runtime version and passes it to `parseDshArgs`.
- `apps/cli/src/args.ts:146-155` — registers `.version(version, '-V, --version', 'output the version number')`.
- `packages/boot/app-boot/src/plugin-compatibility.ts:44-48` — reads app-boot package version.
- `packages/boot/app-boot/package.json:4` — exact version `0.2.3-alpha.2`.

Expected: exit 0 and stdout exactly `0.2.3-alpha.2\n`.

Exact candidate Rust:

- `rust/apps/dsh/Cargo.toml:1-10` — shipped binary package/path is `rust/apps/dsh`.
- `rust/apps/dsh/src/main.rs:25-49` — dispatch handles only Help/Serve/Plugin/DesktopHost.
- `rust/apps/dsh/src/config.rs:71-103` — no `-V`/`--version` arm; unknown leading flag falls through to `--profile <name> is required`.
- `rust/apps/cli/src/units/u019a/args.rs:208-262` contains correct version parsing, but `rust/apps/cli/Cargo.toml:1-8` is library package `dsh-app-cli`, not the shipped `dsh` binary.
