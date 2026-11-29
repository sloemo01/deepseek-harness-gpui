# fleet52 lane attachment-picker-chips — central c9ff5b75 revalidation

Candidate: `c9ff5b7565c004d124b2c523119c712b01256938` (direct central `gpui-rust-rewrite` snapshot).  
Oracle: TypeScript/React `/Users/devin/repos/deepseek-harness` at HEAD `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.  
Method: exact-candidate static extraction with `git show c9ff5b75...:path` (never the mutable parent checkout), mechanical oracle comparison, and a serialized runtime attempt.

## Verdict

**Fail: 9 open defects.** Fleet45 overlap classification: **4 fixed, 9 residual, 0 stale, 0 new** (several residuals changed shape). No new independent attachment-picker/chip defect was counted in this lane.

The central c9ff backend/remediation wave did **not** close the attachment gaps. Mechanical staleness check:

- `rust/apps/dsh-gpui/src/main.rs`, `rust/crates/client/ui-attachment/src/units/u146a/view.rs`, and `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs` are byte-identical between fleet51 `43a8b500...` and candidate `c9ff5b75...` (blob identities in `exact-source-identity-and-grep.txt`).
- The broader fleet51→c9ff diff in `rust/apps/web/src/backend.rs` / `rust/apps/dsh/src/desktop_remote.rs` is session-reading/message-feedback owner enforcement; there is no diff in `rust/crates/client/file-upload`, `ui-conversation`, `ui-attachment`, or the GPUI input-bar files (`fleet51-to-candidate-backend.diff`).
- Therefore the relevant fleet45/fleet51 defect surface was rechecked, not blindly copied; no central upload/access remediation reaches the GPUI composer facts or upload-state machine.

## Fixed since fleet45

1. **APC-003 fixed — continuable-subagent images remain inline.** `intake_composer_paths` computes `ordinary_session` from `subagent.is_none()` and `inline = media.is_some() && !ordinary_session` at candidate `rust/apps/dsh-gpui/src/main.rs:13292-13310`; oracle passes `ordinary = subagent === null` at `packages/client/ui-conversation/src/client/apply.ts:526-528`. Inline prompt parts are emitted at `main.rs:13451-13459`.
2. **APC-004 fixed — upload-state changes wake the composer.** `start_host_listener` drains events every 50 ms, applies them on the UI entity, and calls `cx.notify()` at `main.rs:6633-6650`; progress/settled mutation is at `main.rs:7327-7369`.
3. **APC-006 fixed — no silent inline fallback for non-ready uploads.** Prompt parts filter `attachment.ready()` at `main.rs:13446-13467`; readiness requires inline or receipt, not uploading, no failure at `main.rs:1460-1463`; admission blocks pending rows at `main.rs:13563-13570`.
4. **APC-013 fixed — non-continuable subagent intake refused at owner boundary.** Early localized `attachment.dropBlocked` return at `main.rs:13235-13249`; continuable-child non-images/directories rejected by `intake_rejection` at `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:339-345`.

## Open defects

### APC-001 — major, residual/changed: pathful non-images upload as chips; directories vanish

Oracle `addFiles` converts every non-image host-path file into a `formatFileMention` `@/path` reference insertion and directories into folder references (`apply.ts:498-528`). Candidate `intake_composer_paths` pushes every non-directory path into `composer_attachments` and starts an upload (`main.rs:13298-13334`); there is no reference branch. Directories hit `if path.is_dir() { continue; }` at `main.rs:13299-13301` with no user feedback.

Reproduction: drop `/tmp/notes.pdf` on an ordinary composer. Expected `@/tmp/notes.pdf` mention and no upload chip; actual generic file upload chip. Drop a directory: expected folder mention; actual no visible effect.

### APC-002 — major, changed shape/residual: File slash row and picker are absent entirely

Oracle registers a client-side `file` command with localized `input.file`, paperclip icon, live `inputHub.canPickFiles` availability, and `inputHub.pickFiles` action (`apply.ts:302-311`). Candidate GPUI rows are only host `commands/list` plus skills (`main.rs:12200-12238`, `main.rs:19130-19144`). No composer picker invocation exists. The only `prompt_for_paths` uses are single-directory workspace picking (`ui-directory-picker-native/u134c/local.rs:48-59`, `files:false`) and experimental archive import, not composer file intake. Dead `file` ordering/section code remains at `main.rs:12945,12970`; worse, if a host row named `file` ever appeared, `pick_command_candidate` would execute `/file` as a command rather than open a picker (`main.rs:12388-12408`). File intake is drag-drop-only (`main.rs:19753-19763`, `20288-20298`).

### APC-005 — major, residual: no cancellation or operation-token guard

Oracle aborts superseded operations and checks the exact `AbortController` before every progress/settled write (`service.ts:381-443`). Candidate events carry only attachment id (`main.rs:13351-13378`, `7327-7369`). Retry restarts the same id without a generation/token; removal/retry cancel nothing because `upload_composer_path` passes `None` as the `CancellationToken` argument (`main.rs:1540-1560`; API signature in `file-upload/u167a/client.rs:147-153,184-193`). Late events from an old upload can overwrite retried progress, failure, or receipt state.

### APC-007 — medium, partially fixed/residual: admission lifecycle incomplete

The ordering inversion from fleet45 is fixed: echo registration with `on_accept` now precedes async serialization (`main.rs:13579-13620`). Still missing: oracle `nextPaint()` before encoding (`service.ts:305`) and `onRetire` settlement (`service.ts:296-302`). Candidate passes `on_retire: None` at `main.rs:1757-1763` and directly reads/encodes files in `submit_composer_prompt` (`main.rs:1798-1845`). Acceptance only clears ready chips; unobserved/unaccepted echo retirement has no settlement path.

### APC-008 — major, residual unchanged: prompt/cancel denial hardcoded

Oracle derives `promptDenied`/`cancelDenied` from Session access (`InputBar.tsx:60-66`). Candidate hardcodes both false at `main.rs:19076-19077`; no access projection is consulted. c9ff backend owner-enforcement changes do not alter this UI fact derivation.

### APC-009 — minor, latent/residual: File row presentation data dead/incomplete

The candidate command renderer excludes `file` from localized labels (`main.rs:12927-12940`) and glyphs (`main.rs:13038-13046`), despite a conversation `input.file` localization existing. Because APC-002 prevents the row from appearing, this is latent; if a host row ever appears it also lacks the oracle paperclip/localized presentation.

### APC-010 — major, residual/worsened shape: refusal/failure copy never reaches chips; all failures retryable

Oracle preserves host refusal `reason`, projects localized explanation into the chip, makes it click-to-pin, and treats host-refused uploads as non-retryable (`service.ts:423-428`; `ComposerAttachments.tsx:87-110`). Candidate attachment constructors default `refusal: None` (`u146a/view.rs:47-63,102-121`), and image projection explicitly sets `projection.refusal = None` (`main.rs:13167`). `attachment.failure` is never mapped into visible explanatory copy. Every failure is `Failed { retryable: true }` (`main.rs:1464-1467`). The nominal refusal branch installs only a tooltip/focusable frame with `cursor_default` (`u146a/view.rs:695-712`, tooltip helper `1235-1243`), no click-to-pin behavior. Upload errors are collapsed to strings, losing host refusal details (`main.rs:1564-1568`).

Related admission-copy consequence: failed rows hold submission, but candidate always announces `file.stillUploading` (`main.rs:13563-13565`), whereas oracle chooses failure/refusal copy (`InputBar.tsx:118-122`). This is folded into APC-010 rather than counted separately.

### APC-011 — minor, residual unchanged: lightbox focus/Tab trap mismatch

Oracle focuses the close control and traps Tab (`ImageLightbox.tsx:40-72`). Candidate focuses the container (`u146a/view.rs:319-323`); the close button is focusable but not initially focused, and key handling covers Escape only (`u146a/view.rs:1399-1408`). Escape/backdrop close and opener focus restoration do work (`u146a/view.rs:326-335,1399-1460`).

### APC-012 — major, changed shape/residual: no Session-scope upload access gate

Oracle uses `useAccess('fileUploads/upload') === false` and includes it in intake gating (`InputBar.tsx:63-65,277`). Candidate derives `upload_denied`/`file_intake_available` only from session presence and subagent continuability (`main.rs:19078-19079`). `fileUploads/upload` does not occur in GPUI/input-bar code; only liveshare endpoint classification mentions it. Fleet45's wrong-resource check is gone, but the replacement is no access check at all.

## Exact UI-state matrix

See `pass-fail-matrix.json` (23 rows). Passing static rows include subagent inline images, upload repaint wake, ready-only admission, echo-before-serialization, lightbox Escape/backdrop/focus restore, non-continuable subagent refusal, image-limit prechecks, and chip Remove/Retry event wiring. Failing rows center on reference insertion, picker row, cancellation/stale events, paint/retire lifecycle, access projection, refusal copy/retryability, and lightbox focus.

## Runtime freshness and serialization

- Manifest: `/Users/devin/dsh-fleet52-runtime/build-manifest.json`, candidate `c9ff5b7565c004d124b2c523119c712b01256938`, build exit 0, `built_at` **2026-11-29T09:59:45.796335+00:00**.
- Verified at **2026-11-29T10:03:35Z**: `dsh-gpui` sha256 `a4e46b5376732fe9624fa790c14389fb3770b159a9058bd7489ee1ba08215746`, size 59,335,840, mtime 2026-11-29T09:59:45.675407Z; `dsh` also matched (`binary-verification-full.json`).
- Runtime probe started 2026-11-29T10:03:35Z and waited 300 seconds for `/tmp/dsh52-runtime-lock`. It never acquired the lock; owners included composer-submit-draft-paste, runtime-smoke-version-preview, sync-session-multiclient-residual, memory-payload-node-attribution, stop-click-cancel-residual, and memory-base-light (`runtime-results.json`). No lock was stolen, no dsh/dsh-gpui process was launched, no screenshots exist, and no GUI state was measured.
- Because runtime was blocked, this lane's pass/fail result is exact-candidate static evidence. `/tmp/dsh52-attachment-picker-runtime` was removed after the blocked attempt.

## Artifact map

- `defects.json` — 13 tracked fleet45-overlap defects, 9 open.
- `pass-fail-matrix.json` — exact check matrix with oracle/candidate refs.
- `exact-source-identity-and-grep.txt`, `candidate-wide-picker-grep.txt`, `candidate-picker-symbol-proof.txt`, `candidate-access-grep.txt` — mechanical exact-commit searches.
- `candidate-*.txt` — line-numbered exact candidate excerpts.
- `oracle-*.txt` — line-numbered oracle excerpts.
- `fleet51-to-candidate-backend.diff` — proof that central backend movement did not touch the relevant upload/chip implementation.
- `binary-verification-full.json`, `binary-verification.json`, `runtime-results.json`, `runtime-verification.json`, `logs/runtime-actions.jsonl` — freshness/serialization evidence.
