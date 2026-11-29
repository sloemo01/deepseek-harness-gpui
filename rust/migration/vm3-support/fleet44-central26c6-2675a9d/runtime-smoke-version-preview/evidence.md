# runtime-smoke-version-preview — evidence

Lane: `runtime-smoke-version-preview`  
Candidate validated: `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1`  
Central integration commit: `26c6a2164e6d1a6b3c4324738349bd3e89f5338b`  
TypeScript oracle checkout: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Artifact dir: `/Users/devin/dsh-vm3-support-output/rust/migration/vm3-support/fleet44-central26c6-2675a9d/runtime-smoke-version-preview`

## Verdict

**FAIL — 4 defects.** The exact fresh GPUI binary boots cleanly and paints a fully composed 1280×820 window with backend `Ready` and no panic, but the first-run preview notice remains visually incomplete and cannot be acknowledged through the oracle keyboard path. Keyboard input escapes the supposedly blocking modal into the sidebar. Reduced-motion behavior is statically non-oracle. Separately, `dsh --version` remains the fleet40 CLI parity defect.

## Freshness and serialization chain

| fact | value |
|---|---|
| manifest | `/Users/devin/dsh-fleet44-runtime/build-manifest.json` (copied to `build-manifest-copy.json`) |
| manifest `candidate_commit` | `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1` — exact match |
| manifest `built_at` | `2026-11-29T05:19:43.209565+00:00` |
| `dsh` sha256 measured | `a37345d308c8de33e8280e50be7862c7449b991772f69f7cf17903777cf1ce53` — exact match |
| `dsh-gpui` sha256 measured | `da3cb785c40331299c8a8946dd4fb9fe34004e8a8d6d500fda4733c1130b88f8` — exact match |
| `dsh` size/mtime | 59,587,392 bytes; mtime epoch `1795929582.9871986`, matching manifest mtime `2026-11-29T05:19:42.987199+00:00` |
| `dsh-gpui` size/mtime | 57,649,424 bytes; mtime epoch `1795929583.028807`, matching manifest mtime `2026-11-29T05:19:43.028807+00:00` |
| runtime lock | `/tmp/dsh44-runtime-lock`; acquired only when mkdir succeeded by `run_validation.py` attempt 133 at `2026-11-29T05:28:43.477956Z`; owner file contained this lane/pid; released after process-tree termination at `2026-11-29T05:29:00.784559Z` |
| CLI probe | `2026-11-29T05:28:43.531214Z` |
| GPUI launch | `2026-11-29T05:28:43.539980Z`, pid `42209` |
| backend Ready | detected `2026-11-29T05:28:48.300887Z`; stderr exactly `backend Starting` then `backend Ready` |
| first pid-window screenshot | `2026-11-29T05:28:44.515055Z` |
| settled modal screenshot | `2026-11-29T05:28:49.576492Z` |
| final interaction screenshot | `2026-11-29T05:28:59.728085Z` |
| process/tree cleanup | final exit `-15`; lane-private `/tmp/dsh44-runtime-smoke-version-preview` removed (`runtime_state_removed=true`) |

The first ~130 lock attempts were correctly rejected while other fleet lanes held the lock (`logs/driver-wrapper.log`). This lane did not steal or remove another lane's lock. An unrelated stale GPUI process from another lane existed on the host; every capture used the pid-owned window id `137` belonging to this lane's pid `42209`, and input was directed after pid activation.

Exact driver: `run_validation.py`; GUI primitives: `macgui.py`, `find-window.swift`; action timestamps and screenshot hashes: `logs/runtime-actions.jsonl`; machine summary: `runtime-summary.json`.

## Runtime matrix

| check | result | evidence |
|---|---|---|
| manifest candidate exact | PASS | `build-manifest-copy.json` |
| binary sha256/size/mtime freshness | PASS | `runtime-summary.json` |
| launch/no crash/backend ready | PASS | pid 42209 stayed alive through interactions; no panic in stderr |
| geometry/chrome | PASS | pid-owned window `137`, x=160 y=190 w=1280 h=820; screenshots show traffic lights and sidebar vibrancy |
| clean boot/first observable paint | PASS with timing caveat | `00-paint-early-a.png` at 0.97 s after launch is fully composed; `00`-`03` are byte-identical. No blank frame, prepaint flash, torn text, or partial-alpha overlap was observed. The oracle-equivalent 200 ms enter animation may already have elapsed before the first pid-window capture, so compositing *during* the first 200 ms is not directly captured. |
| preview modal initial content completeness | **FAIL — RSVP-001** | `04-settled-preview-modal.png` |
| implicit dismissal blocked | PASS | `05-after-escape.png` and `06-after-backdrop-click.png` are byte-identical to settled capture |
| keyboard containment/inert underlay | **FAIL — RSVP-002** | `07-after-tab.png`, `08-after-enter.png` |
| positive acknowledge/dismissal | **FAIL — RSVP-001/002** | modal remains in `08`-`10`; composer probe never becomes reachable |
| modal enter motion oracle parity | PASS static / not reproduced as compositing defect | oracle primitive does animate opacity for 200 ms; Rust uses same duration/easing. See fleet40 note below. |
| reduced-motion behavior | **FAIL — RSVP-003** | static exact mismatch |
| `dsh --version` | **FAIL — RSVP-004** | exit 1, empty stdout |

## Defect details

### RSVP-001 — residual fleet40 D1: preview notice clips second paragraph and Continue at 1280×820

Reproduction:

1. Use the sha256-verified `/Users/devin/dsh-fleet44-runtime/dsh-gpui`.
2. Launch with unacknowledged `ui-settings-general.welcomeNoticeVersion` (this lane seeded the namespace without that field and disabled later credential onboarding so the preview step was isolated).
3. Observe the default 1280×820 first-run window.

Observed in `screenshots/04-settled-preview-modal.png`: the card ends immediately after the first paragraph sentence `…will gradually stabilize over time.` The second oracle paragraph (`We look forward to exploring…`) and the primary `Continue` button are not visible. This is stable, not a transient: `00`-`06` are byte-identical before Tab.

Oracle expectation:

- `packages/client/ui-settings-models/src/client/locales.ts:168-170` defines the exact two-paragraph body and `Continue` copy.
- `packages/client/ui-settings-models/src/client/WelcomeNotice.tsx:57-75` splits on `\n\n`, renders every paragraph, then renders the primary Continue button.
- `OnboardingModal.module.css:1-33` gives width `min(600px,100%)`, max-height 100%, 28 px padding, and scroll only if needed; at 1280×820 the full content fits within the oracle overlay's available height.
- `WelcomeNotice.module.css:22-35` requires the right-aligned 120 px-minimum primary action.

Rust exact-candidate references:

- `rust/crates/client/ui-settings-models/src/units/u155c/copy.rs:316-325` has the correct copy.
- `rust/crates/client/ui-settings-models/src/units/u155c/welcome_view.rs:241-294` builds the card/scroll/content/button. The defect is therefore the GPUI layout constraint/scroll sizing, not missing source copy.

Fleet40 overlap: **residual** — visually the same stable clipping reported as fleet40 boot-paint D1.

### RSVP-002 — blocking modal keyboard isolation fails; Tab/Enter operate the sidebar, not Continue

Reproduction:

1. With the modal visible as above, press Tab.
2. `screenshots/07-after-tab.png`: focus ring appears around the underlay sidebar toggle at the top-left window strip, not inside the modal; the modal does not scroll to Continue.
3. Press Enter.
4. `screenshots/08-after-enter.png`: the sidebar collapses (narrow icon rail) while the Preview Notice remains open. The hidden Continue button is not activated.
5. The estimated Continue coordinate click and composer probe afterward do not dismiss or reach the composer (`09`/`10` byte-identical to `08`), because the modal remains mounted.

Oracle expectation: `OnboardingModal.tsx:26-50` marks the application root inert and focuses the title; `WelcomeNotice.tsx:65-73` activates Continue; the primitive modal layer owns modal focus/Escape behavior. Keyboard input must not operate sidebar chrome while the blocking notice is visible.

Rust references: `u155c/welcome_view.rs:110-190` intends to focus title/button and intercept keys; `rust/apps/dsh-gpui/src/main.rs:8213-8253` mounts the overlay; `main.rs:20711-20720` appends it to the root. Runtime proves this intended containment is not effective.

Classification: **newly isolated residual behavior**. It is adjacent to fleet40 D1 and explains why earlier keyboard dismissal attempts failed, but fleet40 did not separately prove the underlay activation.

### RSVP-003 — reduced-motion preference is ignored

Oracle `packages/client/ui-primitives/src/Modal.module.css:24-56` animates mask/dialog opacity normally but lines 55-57 disable the animation under `prefers-reduced-motion: reduce`.

Exact candidate Rust:

- `rust/apps/dsh-gpui/src/main.rs:8232-8240` constructs `WelcomeOverlay` with `reduce_motion: false` unconditionally.
- `rust/crates/client/ui-settings-models/src/units/u155c/welcome_view.rs:300-314` therefore always applies the enter opacity animation.

Reproduction: enable macOS Reduce Motion, launch an unacknowledged first-run profile, observe the notice enter. Expected no opacity animation; actual hardcoded animation path. This is a static mechanical oracle mismatch; no runtime toggle was needed to establish it. Classification: **newly isolated static oracle mismatch**.

### RSVP-004 — residual fleet40 BRF-001: `dsh --version` exit/output violates oracle

Runtime probe exact command:

```sh
/Users/devin/dsh-fleet44-runtime/dsh --version
```

Observed at `2026-11-29T05:28:43.531214Z`:

- exit code `1`
- stdout empty (`logs/dsh-version.stdout`)
- stderr (`logs/dsh-version.stderr`):

```text
Error: --profile <name> is required
Usage: dsh [--profile] <name> [--patch <file>] [app-args...]
       dsh plugin --profile <name> <pnpm-args...>
       dsh desktop-host [<runtime-dir> <project-dir>]
```

Oracle chain:

- `apps/cli/src/bin.ts:27-29` obtains `getDshRuntimeVersion()` and passes it to `parseDshArgs`.
- `apps/cli/src/args.ts:146-155` registers `.version(version, '-V, --version', 'output the version number')`.
- `packages/boot/app-boot/src/plugin-compatibility.ts:44-48` reads the package version.
- `packages/boot/app-boot/package.json:4` is `0.2.3-alpha.2`.

Therefore expected behavior is exit `0`, stdout exactly `0.2.3-alpha.2\n`.

Rust cause: the actual shipped binary is `rust/apps/dsh` (`rust/apps/dsh/Cargo.toml:1-10`), whose `src/config.rs:71-103` has no `-V`/`--version` arm and falls through to `--profile <name> is required`. `rust/apps/cli/src/units/u019a/args.rs` does contain a correct `Version` variant, but `rust/apps/cli/Cargo.toml` defines library package `dsh-app-cli`, not the shipped `dsh` binary entrypoint.

Fleet40 overlap: **residual** — same behavior as fleet40 build-runtime-freshness BRF-001.

## fleet40 reclassification

| fleet40 finding | candidate classification | rationale |
|---|---|---|
| boot-paint D1 clipped notice/no acknowledge path | **residual** as RSVP-001 | exact visual clipping reproduced at candidate |
| boot-paint D2 partial-alpha modal compositing | **stale / not reproduced** | fleet40's premise that the oracle has no enter animation was incorrect: oracle `ui-primitives/src/Modal.module.css:29,47-56` explicitly animates opacity for 200 ms. Candidate Rust uses matching 200 ms cubic-bezier constants (`ui-core/layout/metrics.rs:18-27`; `welcome_view.rs:300-314`). Runtime captures had no garbled overlap, although the first 200 ms was not directly sampled. |
| build-runtime-freshness BRF-001 `dsh --version` | **residual** as RSVP-004 | same exit 1 behavior on exact candidate binary |

## Static oracle comparison notes

Machine-readable static extraction is `static-analysis.json`; source excerpts with exact line numbers are under `excerpts/`. Important correction to fleet40: the relevant modal implementation is `u155c/welcome_view.rs`, not the older `u155b/onboarding.rs` excerpt quoted in fleet40. All exact candidate Rust evidence here was obtained using `git show 2675a9da7b56bebc9de1c7531ad02a036ac1b2b1:<path>` without switching branches or editing either repository.

Mechanical matches:

- English copy exactly matches (`excerpts/rust-welcome-copy-en-exact.txt` vs `excerpts/oracle-welcome-copy-en.txt`).
- Paragraph splitting, error placement, Continue label/min-width, 600 px width, 28/24 px padding, overflow scrolling, and narrow full-width action all have direct counterparts.
- Normal enter motion matches: oracle CSS `--ds-transition-duration: 0.2s`, `--ds-ease-in-out: cubic-bezier(0.4,0,0.2,1)`; Rust `STANDARD=200ms`, same cubic constants.

## Artifact and cleanup discipline

- Artifact size after validation: about 1.5 MB.
- No binaries, `node_modules`, payload caches, extraction trees, target dirs, or isolated-home state copied here.
- Lane-private runtime `/tmp/dsh44-runtime-smoke-version-preview` was deleted.
- No product source files were edited; no commits/pushes/PRs; no cargo builds or dependency installs.
