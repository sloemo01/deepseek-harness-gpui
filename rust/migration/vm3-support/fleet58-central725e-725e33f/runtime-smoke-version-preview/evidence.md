# runtime-smoke-version-preview — central725e / 725e33f

## Verdict

FAIL: exact candidate central725e runtime validation completed with 4 defect(s). Ordinary dsh version probes exact=True; boot/backend ready final=True; modal present=True; implicit dismissal blocked=True.

Machine-readable verdicts: `result.json`, `defects.json`, `pass-fail-matrix.json`, `runtime-timings.json`, `runtime-behavior-analysis.json`, `runtime-capture-analysis.json`.

## Exact runtime provenance and timestamps

- Manifest: `/Users/devin/dsh-fleet58-runtime/build-manifest.json`, candidate `725e33f29b3c3e336fa9aade145c7de68d95701b`, built `2026-11-29T14:26:27.184922+00:00`.
- `/Users/devin/dsh-fleet58-runtime/dsh`: sha256 `2aa1f7631932042c4711bfa7c48a591510971c5f549df3a08cf832cda88dafcd`, size 62089632, mtime `2026-11-29T14:26:26.971022+00:00`; exact match `True`.
- `/Users/devin/dsh-fleet58-runtime/dsh-gpui`: sha256 `fb7cb4cc59fa7c844358fdfc349efc51b2ca603557947d4196e1d37af945eeda`, size 60798768, mtime `2026-11-29T14:26:27.045220+00:00`; exact match `True`.
- Runtime worktree `/Users/devin/dsh-central-baea` HEAD exactly `725e33f29b3c3e336fa9aade145c7de68d95701b` (`central-baea-checkout-verification.txt`).
- Lock `/tmp/dsh58-runtime-lock` acquired at `2026-11-29T14:30:53.503247Z`; released at `2026-11-29T14:31:32.435540Z`. The backend-ready poll ended before the final Ready line was observed, but the completed stderr log does contain `backend Ready`; the subsequent startup workspace/session and onboarding mount prove the backend startup path proceeded.
- CLI probes began at `2026-11-29T14:30:53.558436Z`. GUI launched at `2026-11-29T14:30:53.603862Z` as pid 54979, cwd `/Users/devin/dsh-central-baea`, fresh isolated HOME/profile/instance state. The payload materialized fresh inside lane temp and was removed afterward.
- First pid-owned window capture `2026-11-29T14:30:54.125137Z`; backend-ready poll ended without seeing Ready at `2026-11-29T14:31:13.704248Z`; completed stderr contains Ready and the session-dependent modal was settled at `2026-11-29T14:31:16.778391Z`; final screenshot `2026-11-29T14:31:28.281053Z`; cleanup finished `2026-11-29T14:31:32.435522Z`.
- Runtime state removed: `True`. Controlled final exit: `-15`.

## Version oracle behavior

Ordinary `dsh --version`, `dsh -V`, `dsh custom --version`, and `dsh --version` in a project containing a conflicting `.env` results are in `runtime-summary.json` / `runtime-behavior-analysis.json`. Oracle references: `apps/cli/src/args.ts` Commander `-V, --version`, `apps/cli/src/bin.ts` printing `getDshRuntimeVersion()`, and `packages/boot/app-boot/package.json` version `0.2.3-alpha.2`. Rust exact source implements the launcher boundary at `rust/apps/dsh/src/config.rs:272` and print path at `rust/apps/dsh/src/main.rs:50`.

Environment-dependent probe: `DSH_RUNTIME_VERSION=9.9.9-oracle-mismatch-probe` stdout was `'9.9.9-oracle-mismatch-probe\n'`; the oracle's `getDshRuntimeVersion` reads only the app-boot package manifest and does not consult that variable.

## Static candidate delta

`relevant-diff-fleet57-to-candidate.txt` shows post-fleet57 changes only in `rust/apps/dsh-gpui/src/main.rs` among the implicated files; `welcome_view.rs`, `copy.rs`, `dsh` version handling, and `compatibility.rs` remain byte-identical (`static-analysis.json` `blob_continuity`). The main.rs delta contains no Welcome/shortcut_modal/reduce_motion hunk, while line numbers shifted because unrelated post-fleet57 features were inserted. Therefore RSVP-001/002/003 are not merely copied forward: their exact implementation evidence remains present at central725e, and the fresh runtime above directly revalidates the visible behavior.

## Fleet57 baseline comparison

Fleet57 central4265 artifacts were used only as the prior-candidate baseline. The current verdict above comes from fresh central725e binaries and exact `git show 725e33f2:<path>` source reads. Relevant implementation blobs are unchanged except `main.rs`; its 274-line post-fleet57 diff has no `Welcome`/`welcome_view`/`shortcut_modal`/`reduce_motion`/`is_visible` matching line (`main-diff-welcome-grep.txt`). Dispositions relative to fleet57: RSVP-001/002/003 residual unchanged and runtime-reproduced; RSVP-004/005 fixed remain fixed; RSVP-006 is the same oracle mismatch runtime-reproduced at central725e (still `new` only in the fleet45-overlap taxonomy).

## Defect dispositions

### RSVP-001 — residual — Preview notice initially clips the second paragraph and Continue button at the oracle default 1280x820 geometry

Directly re-reached at central725e. The initial settled modal has no detectable primary Continue control; after explicit mouse-wheel scrolling the same detector finds the primary button. Exact candidate source is byte-identical to fleet57 for welcome_view.rs and still uses a 600px card with an internal overflow-y-scroll child.

### RSVP-002 — residual — Blocking preview modal does not implement the oracle keyboard-focus/inert-underlay contract

Directly revalidated at central725e. Escape and backdrop click do not dismiss the modal, but pressing Enter changes the underlying shell sidebar (objective pixel probes at x=80/150 move from sidebar dark to masked content colors) while the modal remains present. Exact source still has zero shell WelcomeNotice.is_visible uses and shortcut_modal omits the welcome notice.

### RSVP-003 — residual — Reduced-motion users still get the preview notice opacity animation because the shell hardcodes reduce_motion=false

Exact candidate rust/apps/dsh-gpui/src/main.rs:8692 constructs WelcomeOverlay with reduce_motion: false unconditionally; welcome_view.rs:300-314 therefore always takes the opacity animation path. The welcome-view implementation is byte-identical to fleet57; main.rs shifted only because unrelated post-fleet57 features were inserted.

### RSVP-006 — new — dsh --version honors a DSH_RUNTIME_VERSION environment override that the oracle version source does not read

Exact candidate compatibility.rs reads DSH_RUNTIME_VERSION and uses any non-empty value. Runtime probe with DSH_RUNTIME_VERSION=9.9.9-oracle-mismatch-probe printed the override instead of 0.2.3-alpha.2. Ordinary unset-environment output is correct, so this is an environment-dependent oracle mismatch.

### Fixed dispositions

- RSVP-004 (implicit dismissal) is `fixed`: Escape/backdrop captures and mask evidence are in `runtime-behavior-analysis.json`.
- RSVP-005 (startup session/modal mounting) is `fixed`: the Preview Notice was detected from `screenshots/04w-03s-waiting-preview-modal.png`.

## Oracle/static reference indexes

See `rust-refs.txt`, `oracle-refs.txt`, `static-analysis.json`, and `excerpts/`. Exact oracle commit: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.
