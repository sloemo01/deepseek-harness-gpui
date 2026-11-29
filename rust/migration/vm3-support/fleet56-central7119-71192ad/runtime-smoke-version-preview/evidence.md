# runtime-smoke-version-preview — central7119 / 71192adb

## Verdict

FAIL. Exact candidate `71192adb8480ad4c6102f808a241edc620829e61` boots and paints cleanly, creates the startup session, mounts the Preview Notice, and every `dsh` version probe exactly matches the TypeScript/React oracle (`0.2.3-alpha.2\n`, exit 0, empty stderr). Fleet55's critical RSVP-005 non-mounting defect is fixed in this authoritative fresh-payload run, and RSVP-004 implicit dismissal remains fixed. Three residual defects remain: RSVP-001 initial content clipping, RSVP-002 keyboard/underlay containment, and RSVP-003 reduced-motion hardcoding.

Machine-readable verdicts: `result.json`, `defects.json`, `pass-fail-matrix.json`, `runtime-timings.json`, `runtime-capture-analysis.json`, `startup-session-state.json`.

## Exact runtime provenance and timestamps

- Manifest: `/Users/devin/dsh-fleet56-runtime/build-manifest.json`, candidate `71192adb8480ad4c6102f808a241edc620829e61`, built `2026-11-29T13:05:31.842708+00:00`.
- `/Users/devin/dsh-fleet56-runtime/dsh`: sha256 `961d514e8566d7b3ce23bbfd620fd6f387cc508b1f831e2dbfd3e5719191c649`, size 60550000, mtime `2026-11-29T13:05:31.650681+00:00`; exact match.
- `/Users/devin/dsh-fleet56-runtime/dsh-gpui`: sha256 `965e85259f389591618204ccfee23d5094fd0c920e309c7a8c6d54995f8f1461`, size 60595824, mtime `2026-11-29T13:05:31.715468+00:00`; exact match.
- Runtime worktree `/Users/devin/dsh-central-baea` HEAD exactly `71192adb8480ad4c6102f808a241edc620829e61` (`central-baea-checkout-verification.txt`).
- Lock `/tmp/dsh56-runtime-lock` acquired by pid 86544 at `2026-11-29T13:29:20.075710Z`; released at `2026-11-29T13:29:54.013317Z`.
- CLI probes at `2026-11-29T13:29:20.120725Z`-`13:29:20.148420Z`.
- GUI launched at `2026-11-29T13:29:20.150062Z` as pid 87232, cwd `/Users/devin/dsh-central-baea`, fresh isolated HOME/profile/instance state. The legacy plugin payload was materialized fresh inside lane temp, not reused from the shared cache.
- First window capture `13:29:20.642223Z`; backend Ready `13:29:35.167158Z`; Preview Notice detected `13:29:38.750932Z`; final screenshot `13:29:50.138364Z`; cleanup finished `13:29:54.013867Z`; `/tmp/dsh56-runtime-smoke-version-preview` absent afterward.
- `dsh-gpui.stderr.log` contains only `backend Starting` / `backend Ready`; no panic. Controlled final exit was -15 after evidence collection.

## Version oracle behavior

`dsh --version`, `dsh -V`, `dsh custom --version`, and `dsh --version` in a project containing a conflicting `.env` all exited 0 with stdout exactly `0.2.3-alpha.2\n` and empty stderr. This matches oracle `apps/cli/src/args.ts` Commander `-V, --version`, `apps/cli/src/bin.ts` printing `getDshRuntimeVersion()`, and `packages/boot/app-boot/package.json` version `0.2.3-alpha.2`. Rust exact source implements the launcher boundary at `rust/apps/dsh/src/config.rs:272` and print path at `rust/apps/dsh/src/main.rs:50`.

## Boot, startup session, and Preview Notice

Early window captures `screenshots/00a` through `03` are stable and non-black; the shell paints without crashing. After backend initialization, the workspace state records default workspace `83de4093-c82f-49ac-bebf-5ef84fbf4eac` and session `session-417c38fc-e9ee-4429-8486-05f74dcc8239` (`startup-session-state.json`). The modal then composited as one mask+dialog and was detected in `screenshots/04w-03s-waiting-preview-modal.png` / `04-settled-preview-modal.png` (mask fraction 0.5832831554878048). This directly fixes fleet55 RSVP-005 for the authoritative exact-payload run.

Visible copy matches the exact oracle literals: title `Preview Notice`, both body paragraphs (the second after scrolling), and `Continue`. Static copy comparison in `static-analysis.json` reports exact literal matches for title/body/continue/error.

## Defects revalidated

### RSVP-001 — residual — initial clipping

`screenshots/04-settled-preview-modal.png` at 1280x820 initially shows only the title and first paragraph; the second paragraph and Continue are clipped. `screenshots/09-after-modal-scroll.png` shows the second paragraph and Continue after mouse-wheel scrolling. Oracle layout expects the complete notice initially visible. Residual, now directly runtime-reached rather than latent.

### RSVP-002 — residual — keyboard/inert-underlay mismatch

Escape and backdrop click correctly do not dismiss the modal: screenshots 04, 05, and 06 are byte-identical. Tab also leaves the visible capture byte-identical. Pressing Enter at `13:29:42.236324Z` does not activate Continue; `screenshots/08-after-enter.png` instead shows the underlying left rail collapsed while the modal remains. This is direct runtime proof that keyboard interaction reaches shell state beneath the blocking modal, contrary to oracle root-inert/modal-layer behavior. Exact static source corroborates zero shell `WelcomeNotice.is_visible()` uses and no welcome entry in `shortcut_modal`.

### RSVP-003 — residual — reduced motion

Exact candidate `rust/apps/dsh-gpui/src/main.rs:8653` still hardcodes `reduce_motion: false`; `welcome_view.rs:300-314` therefore always uses opacity animation. Oracle `packages/client/ui-primitives/src/Modal.module.css:55-57` disables animation under `prefers-reduced-motion: reduce`.

### Fixed dispositions

- RSVP-004 remains fixed: implicit Escape/backdrop dismissal is blocked.
- RSVP-005 is fixed at fleet56 in the authoritative run: startup session creation completes and the Preview Notice mounts.

## Positive dismissal

After scrolling, the primary button detector found one candidate at crop coordinates x802-897/y452-487 (center 849,469). Clicking it at `13:29:46.736220Z` dismissed the modal by `13:29:48.609173Z`. Settings then recorded `welcomeNoticeVersion: "2026-09-28.1"` revision 1. `screenshots/11-after-composer-probe.png` shows the composer accepting `preview dismissal probe` after dismissal.

## Harness corrections / non-authoritative attempts

- `seeded-attempt1-settings-seeded/` is quarantined: the inherited fleet55 harness preseeded settings/workspace files, but central7119 profile-settings isolation makes those files live product state, so it was not a true first boot.
- `invalid-attempt-empty-cwd-shared-payload-cache/` is quarantined: it reused the shared legacy-plugin-payload cache whose key/mtime does not prove exact candidate payload freshness. Its no-modal outcome is not product evidence.
- During harness retries, one same-lane orphaned lock/process tree was identified and cleaned before the authoritative run; no other lane's lock was stolen. The authoritative lock owner and timing above are the evidence of record.

## Oracle/static reference indexes

See `rust-refs.txt`, `oracle-refs.txt`, `static-analysis.json`, and `excerpts/`. Exact oracle commit: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.
