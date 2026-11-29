# fleet47 runtime-smoke-version-preview evidence

Lane: `runtime-smoke-version-preview`  
Candidate: `a70f8725f89a66a9ba425bb05e98adaf4003fe28`  
Integration manifest central: `eb495ec39`  
TypeScript oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Status: **fail** — 4 defects, all fleet45 residuals; no fleet45 defect was verified fixed and no new lane defect was found.

## Runtime freshness and serialization

Manifest: `/Users/devin/dsh-fleet47-runtime/build-manifest.json`

- `candidate_commit`: `a70f8725f89a66a9ba425bb05e98adaf4003fe28` — exact match.
- `built_at`: `2026-11-29T06:54:46.166035+00:00`.
- `dsh`: sha256 `7424dac1b4d90a583f3e3211997a5ab28d9a507092992d3a46a4037579c0cff0`, size 61322320, mtime `2026-11-29T06:54:45.939715+00:00`; exact match.
- `dsh-gpui`: sha256 `4bf12c2cc894d0799ae1e714ffb08db3d1e0f704b3b8e6ef501511ad12af679d`, size 59187744, mtime `2026-11-29T06:54:46.046031+00:00`; exact match.

Copies/comparisons: `build-manifest-copy.json`, `binary-verification.json`.

Runtime serialization:

- Lock: `/tmp/dsh47-runtime-lock`.
- Owner: `lane=runtime-smoke-version-preview`, pid `40262`.
- Acquired: `2026-11-29T07:02:10.203623Z`.
- Released: `2026-11-29T07:02:22.683189Z`.
- Cross-lane independent observations are preserved in `logs/lock-observation.txt`.
- GUI pid 25517 was absent after cleanup; `/tmp/dsh47-runtime-smoke-version-preview` and `/tmp/dsh47-rsvp-find-window` were removed.

Runtime timeline:

- Driver started/waited for contested fleet lock: `2026-11-29T06:58:00.212461Z`.
- Lock acquired: `2026-11-29T07:02:10.203623Z`.
- CLI probe: `2026-11-29T07:02:10.257963Z`.
- GUI launched: `2026-11-29T07:02:10.266808Z` (about 11m24s after binary build).
- First pid-owned window screenshot: `2026-11-29T07:02:10.816299Z` (+0.549s after launch).
- Settled modal screenshot: `2026-11-29T07:02:13.291510Z`.
- Final screenshot: `2026-11-29T07:02:21.657616Z`.
- Cleanup/lock release finished: `2026-11-29T07:02:22.683189Z`.

## Clean boot/paint

Pass.

- `logs/dsh-gpui.stderr.log` contains only `dsh-gpui: backend Starting` and `dsh-gpui: backend Ready`; stdout is empty and no panic text appears.
- Backend Ready was detected by `2026-11-29T07:02:12.227145Z`.
- Window 638 belonged to pid 25517 and remained `1280x820` at x=160,y=190 throughout measurement.
- `screenshots/00a-paint-early-aa.png` (+0.549s) is coherent and shows the oracle-style modal opacity fade. It is not a tearing defect: both oracle and Rust specify opacity enter animation.
- `screenshots/00b-paint-early-ab.png` (+0.742s) is fully composed/opaque and byte-identical through `06-after-backdrop-click.png`; no independent modal fragment, blank frame, torn text, or unstable compositing appeared.

## Preview modal content and atomicity

Copy/layout source parity is mechanically close, but runtime content completeness fails.

Static passes:

- Rust copy exactly matches oracle copy (`static-analysis.json` `welcome_copy_exact=true`).
- Rust splits the exact `\n\n` body into paragraphs, uses width 600/max-height-full/overflow-y-scroll/28px padding, and constructs the Continue row (`welcome_view.rs:241-293`).
- The oracle uses the same copy and layout contract (`WelcomeNotice.tsx:57-75`, `locales.ts:168-170`, `OnboardingModal.module.css:1-33`, `WelcomeNotice.module.css:22-35`).

Runtime failure (RSVP-001, fleet45 residual):

- `screenshots/00b-paint-early-ab.png` and `screenshots/04-settled-preview-modal.png` show only the title and first body paragraph.
- The second paragraph and the primary Continue button are not visible.
- Captures `00b`, `00c`, `01`, `02`, `03`, `04`, `05`, and `06` are byte-identical (`runtime-capture-analysis.json` identical capture group), so this is stable layout rather than an enter-animation sample.

Atomicity/compositing pass with caveat:

- The first pid-owned frame samples the expected opacity transition; by the next frame (+193ms) the modal is fully opaque and stable.
- This matches the oracle's normal enter-motion design. It does not excuse the missing content described above.

## Preview modal dismissal and keyboard isolation

Implicit dismissal passes:

- Escape capture `screenshots/05-after-escape.png` is byte-identical to settled modal.
- Backdrop-click capture `screenshots/06-after-backdrop-click.png` is byte-identical to settled modal.
- `runtime-capture-analysis.json` `implicit_dismissal_static=true`.

Keyboard containment/positive dismissal fails (RSVP-002, fleet45 residual):

- `screenshots/07-after-tab.png` shows the focus ring on the underlay sidebar toggle.
- `screenshots/08-after-enter.png` shows the sidebar collapsed while the Preview Notice remains open.
- `screenshots/08-after-enter.png`, `09-after-continue-click.png`, and `10-after-composer-probe.png` are byte-identical: Enter did not acknowledge, the estimated Continue click did not acknowledge, and the composer probe could not reach the composer.
- Exact-candidate static inspection explains the oracle mismatch: the shell does not use `WelcomeNotice.is_visible()` for inertness, and `shortcut_modal` (`main.rs:9282-9287`) omits the welcome overlay while root capture input remains active (`main.rs:20830`).

## Reduced motion

Fail (RSVP-003, fleet45 residual, static exact mismatch).

- Oracle `Modal.module.css:55-57` disables mask/dialog animation under `prefers-reduced-motion: reduce`.
- Rust shell still hardcodes `reduce_motion: false` at `main.rs:8600`.
- Therefore `welcome_view.rs:300-314` always chooses opacity animation in the shipped shell.

## `dsh --version`

Fail (RSVP-004, fleet45 residual).

Observed at `2026-11-29T07:02:10.257963Z` under the runtime lock:

- Command: `/Users/devin/dsh-fleet47-runtime/dsh --version`
- Exit: 1
- stdout: empty (`logs/dsh-version.stdout`)
- stderr (`logs/dsh-version.stderr`):

```text
Error: --profile <name> is required
Usage: dsh [--profile] <name> [--patch <file>] [app-args...]
       dsh plugin --profile <name> <pnpm-args...>
       dsh desktop-host [<runtime-dir> <project-dir>]
```

Oracle expectation: exit 0 and exactly `0.2.3-alpha.2\n` on stdout (`apps/cli/src/bin.ts:27-29`, `apps/cli/src/args.ts:146-155`, `packages/boot/app-boot/package.json:4`).

Static cause remains: shipped `rust/apps/dsh/src/config.rs:71-116` has no version arm; the separate `rust/apps/cli/src/units/u019a/args.rs:205-275` implementation that recognizes `--version` is not the shipped `rust/apps/dsh` parser.

## fleet45 overlap disposition

| fleet45 defect | fleet47 disposition | evidence |
|---|---|---|
| RSVP-001 clipped content/Continue | residual | stable clipped captures 00b/04 |
| RSVP-002 keyboard isolation/inertness | residual | 07 focus underlay; 08 sidebar collapses |
| RSVP-003 reduced motion ignored | residual | `main.rs:8600` hardcoded false |
| RSVP-004 `dsh --version` exit 1 | residual | fresh runtime probe exit 1 |

Fixed fleet45 defects: none.  
New fleet47 defects in this lane: none.

## Artifact map

- Machine result: `result.json`
- Defects: `defects.json`
- Pass/fail matrix: `pass-fail-matrix.json`
- Static comparison: `static-analysis.json`, `evidence-static.md`, `excerpts/`
- Runtime summary/comparison: `runtime-summary.json`, `runtime-capture-analysis.json`
- Runtime action log: `logs/runtime-actions.jsonl`
- Version probe: `logs/dsh-version.stdout`, `logs/dsh-version.stderr`
- GUI logs: `logs/dsh-gpui.stdout.log`, `logs/dsh-gpui.stderr.log`
- Lock evidence: `logs/lock-observation.txt`
- Screenshots: `screenshots/`
- Exact commands: `commands.txt`
- Driver/helper sources used for evidence collection: `run_validation.py`, `macgui.py`, `find-window.swift`, `analyze_runtime.py`
