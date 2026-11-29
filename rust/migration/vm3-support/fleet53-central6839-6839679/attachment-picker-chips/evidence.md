# fleet53 lane attachment-picker-chips — central 6839679c revalidation

Candidate: `6839679c8d6163bd9a392e397c242a1b385b661f` (direct central `gpui-rust-rewrite` snapshot).  
Oracle: TypeScript/React `/Users/devin/repos/deepseek-harness` at HEAD `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.  
Method: exact-candidate `git show`/`git grep` static extraction, mechanical oracle comparison, and a serialized fresh-binary GUI probe. No mutable parent-checkout source was used as evidence.

## Verdict

**Fail: 11 open defects.** Fleet45 overlap: **4 fixed, 9 residual/changed, 0 stale**; **2 new defects** are reported (APC-014, APC-015). The central 6839679 backend/plugin/upload remediation did not change the relevant GPUI client consumer: `rust/crates/client` has no diff from fleet52 c9ff5b75, and the principal GPUI attachment/input blobs are byte-identical (`exact-source-identity.txt`). Conclusions were nevertheless rechecked against exact candidate excerpts rather than copied.

## Fixed since fleet45 and still fixed

1. **APC-003 fixed** — continuable-subagent images remain inline: `main.rs:13292-13310` computes `ordinary_session`/`inline`, and `main.rs:13451-13459` emits inline image prompt parts. Oracle anchor `apply.ts:526-528`.
2. **APC-004 fixed** — upload-state changes wake the composer: `main.rs:6633-6650` drains every 50 ms and calls `cx.notify()`; `main.rs:7327-7369` applies progress/settled state.
3. **APC-006 fixed** — non-ready uploads do not silently fall back inline: `main.rs:13446-13467` filters `ready()` and `main.rs:13563-13570` blocks pending admission.
4. **APC-013 fixed** — non-continuable subagent intake is refused at the owner boundary: `main.rs:13235-13249`; continuable-child non-image/directories rejected at `input_bar.rs:339-345`.

## Open defects and exact reproduction

### APC-001 — major, residual: Pathful non-image files upload as chips instead of becoming file-reference mentions; directories silently vanish
- Oracle refs: `packages/client/ui-conversation/src/client/apply.ts:498-528`.
- Candidate refs: `rust/apps/dsh-gpui/src/main.rs:13250-13334`.
- Reproduction/expected/actual:
  1. In an ordinary desktop Session, drop or otherwise admit /tmp/notes.pdf.
  - Oracle expectation: insert an @/tmp/notes.pdf file mention and do not create an upload chip.
  - Candidate: creates a generic file attachment and starts upload because every non-directory path enters composer_attachments.
  1. Drop a directory. Oracle expectation: insert a folder reference or a visible refusal; candidate hits path.is_dir() continue with no chip, mention, or error.
- Impact: Users unknowingly upload potentially sensitive local files rather than referencing paths; directory intake is invisible.

### APC-002 — major, residual/changed (fleet45 row existed but bypassed its gate; current row/picker feature is missing entirely): The oracle File slash action and native file picker are absent; intake is effectively external-drop-only
- Oracle refs: `packages/client/ui-conversation/src/client/apply.ts:302-311`, `packages/client/ui-conversation/src/client/input/facade.ts:749-760`, `packages/client/ui-conversation/src/client/input/editor/view-binding.ts:109-117`, `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:522-529`.
- Candidate refs: `rust/apps/dsh-gpui/src/main.rs:12200-12238`, `rust/apps/dsh-gpui/src/main.rs:12388-12408`, `rust/apps/dsh-gpui/src/main.rs:12911-13116`, `candidate-picker-upload-grep.txt`.
- Reproduction/expected/actual:
  1. Open an ordinary Session composer and type / at leading position.
  - Oracle expectation: a File row whose availability mirrors the mounted picker and whose action opens the native file dialog.
  - Candidate: slash rows come only from commands/list plus skills; there is no client-side File registration, no picker binding, no hidden/native file input, and no prompt_for_paths composer usage.
- Impact: Mouse/keyboard users cannot deliberately pick files through the oracle UI contract.

### APC-005 — major, residual: No operation-token guard or cancellation owner: stale upload progress/settled events can clobber retry state
- Oracle refs: `packages/client/ui-conversation/src/client/service.ts:382-443`, `packages/client/ui-conversation/src/client/service.ts:514-529`.
- Candidate refs: `rust/apps/dsh-gpui/src/main.rs:13339-13378`, `rust/apps/dsh-gpui/src/main.rs:13381-13425`, `rust/apps/dsh-gpui/src/main.rs:7327-7369`, `rust/apps/dsh-gpui/src/main.rs:1536-1560`.
- Reproduction/expected/actual:
  1. Force an upload failure and click retry.
  1. Deliver a late progress or settled callback from the first operation after the retry starts.
  - Oracle ignores the callback unless its AbortController is still current and removal aborts the operation.
  - Candidate events carry only attachment id; retry reuses that id, passes no cancellation token, and the event handler overwrites the row without any generation/token check.
  - Separately, remove a large in-flight chip: remove_composer_attachment only drops the row and never passes/uses an UploadCancellationToken, so the network operation continues invisibly.
- Impact: A failed/cancelled upload can mark a healthy retry failed or rewrite progress; removal also leaves network work running.

### APC-007 — major, residual/changed (echo is now registered before serialization, but paint/retirement ownership remains missing): Attachment submission lacks next-paint/onRetire settlement, and pre-prompt serialization failure can strand the pending echo
- Oracle refs: `packages/client/ui-conversation/src/client/service.ts:221-230`, `packages/client/ui-conversation/src/client/service.ts:285-319`, `packages/client/ui-conversation/src/client/service.ts:597-617`.
- Candidate refs: `rust/apps/dsh-gpui/src/main.rs:1745-1771`, `rust/apps/dsh-gpui/src/main.rs:13554-13688`, `rust/apps/dsh-gpui/src/main.rs:1796-1840`, `rust/crates/api/session-controller/src/units/u003/session.rs:409-452`, `rust/crates/api/session-controller/src/units/u003/session.rs:1636-1677`.
- Reproduction/expected/actual:
  1. In a continuable subagent, admit an inline image, then delete or rename its source file before submitting.
  1. Submit the composer.
  - Oracle expectation: serialization failure abandons the pending echo and surfaces the error.
  - Candidate: begin_submission registers the echo, but submit_composer_prompt fails during tokio::fs::read before session.prompt; the SubmissionHandle is dropped without abandon(), and no retire_failed_submission/on_retire path runs.
  - For successful serialization, oracle still waits one paint and uses onRetire observed/unobserved settlement; candidate passes on_retire None and merely clears ready rows after admission.
- Impact: A missing/unreadable inline image can leave a permanent pending echo and attachment ownership unsettled; large successful submissions also skip the exact paint/retirement lifecycle.

### APC-008 — major, residual: Shared/free prompt and cancel access states are hardcoded out of the input bar
- Oracle refs: `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:60-66`.
- Candidate refs: `rust/apps/dsh-gpui/src/main.rs:19071-19079`.
- Reproduction/expected/actual:
  1. Open a shared/free Session view whose access frame omits session/prompt or session/cancel.
  - Oracle expectation: Send or Stop is omitted rather than merely failing later.
  - Candidate hard-codes prompt_denied:false and cancel_denied:false, so exact chrome cannot follow the access frame.
- Impact: Read-only/shared viewers see actions they cannot perform and receive late failures rather than correct chrome.

### APC-009 — minor, residual/latent (currently subordinated to APC-002 because the row is absent): File row presentation data remains incomplete/dead: no localized input.file label or paperclip glyph
- Oracle refs: `packages/client/ui-conversation/src/client/apply.ts:304-310`, `packages/client/ui-commands/tests/service.client.spec.ts:407`.
- Candidate refs: `rust/apps/dsh-gpui/src/main.rs:12927-12946`, `rust/apps/dsh-gpui/src/main.rs:13037-13046`.
- Reproduction/expected/actual:
  1. Cause a command named file to appear in the candidate slash catalog (or inspect the implemented presentation table).
  - Oracle expectation: localized File label, paperclip icon, Add section.
  - Candidate includes file in Add-section ordering but omits file from the localized-label and glyph matches, so it renders lowercase file with no paperclip affordance.
- Impact: Even if a host command named file appears, its presentation is not the oracle File action.

### APC-010 — major, residual/changed/expanded: Refusal/failure explanations never reach chips; every failure is retryable; refusal UI has no click-to-pin; failed-upload hold copy is wrong
- Oracle refs: `packages/client/ui-conversation/src/client/service.ts:423-428`, `packages/client/ui-attachment/src/client/ComposerAttachments.tsx:87-109`, `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:118-122`.
- Candidate refs: `rust/apps/dsh-gpui/src/main.rs:1460-1473`, `rust/apps/dsh-gpui/src/main.rs:13148-13181`, `rust/apps/dsh-gpui/src/main.rs:1564-1567`, `rust/crates/client/file-upload/src/units/u167a/client.rs:380-392`, `rust/apps/dsh-gpui/src/main.rs:13563-13570`, `rust/crates/client/ui-attachment/src/units/u146a/view.rs:688-713`.
- Reproduction/expected/actual:
  1. Force a Host attachment refusal such as an image dimension/type violation.
  - Oracle expectation: the upload state carries reason; the chip shows localized refusal, is non-retryable for a refusal, and click/tap pins the explanation.
  - Candidate stores only a plain error string, then sync_composer_attachment_view sets projection.refusal=None; upload_state marks every failure retryable.
  1. Press Enter while the failed row remains. Oracle names the failure/refusal; candidate always uses file.stillUploading.
- Impact: Users cannot distinguish permanent host refusals from transient failures and receive misleading still-uploading copy.

### APC-011 — minor, residual: Preview lightbox focus goes to the container and has no close-control initial focus or Tab trap
- Oracle refs: `packages/client/ui-primitives/src/ImageLightbox.tsx:40-72`.
- Candidate refs: `rust/crates/client/ui-attachment/src/units/u146a/view.rs:313-336`, `rust/crates/client/ui-attachment/src/units/u146a/view.rs:1391-1460`.
- Reproduction/expected/actual:
  1. Open an image preview from a composer chip.
  1. Inspect initial focus and press Tab.
  - Oracle expectation: close control initially focused and Tab trapped while modal; Escape/backdrop close and opener focus restore.
  - Candidate focuses preview_focus attached to the container; Escape/backdrop/close and opener restore exist, but there is no close-button focus or Tab trap.
- Impact: Keyboard users can lose the modal control position or tab behind the lightbox.

### APC-012 — major, residual/changed (fleet45 checked the wrong global resource; current GPUI does not consult the action at all): fileUploads/upload Session-scope access is not projected or enforced in composer intake facts
- Oracle refs: `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:60-66`, `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:247-277`, `packages/client/ui-session/src/client/index.ts:155-156,630-637`.
- Candidate refs: `rust/apps/dsh-gpui/src/main.rs:19076-19080`, `candidate-fileupload-access-allgrep.txt`.
- Reproduction/expected/actual:
  1. Open a shared/free Session whose Session resource omits fileUploads/upload.
  - Oracle expectation: file intake is absent/disabled exactly.
  - Candidate upload_denied is only !session_present or non-continuable subagent; git grep finds no fileUploads/upload use in dsh-gpui.
  - Conversely, a Session-scoped grant cannot enable intake through the oracle access rule.
- Impact: Upload admission chrome diverges from shared/free authorization and depends on late backend rejection.

### APC-014 — major, new: External-path drop admission bypasses the live locked/machine-busy/upload gate
- Oracle refs: `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:247-277`.
- Candidate refs: `rust/apps/dsh-gpui/src/main.rs:13213-13290`, `rust/apps/dsh-gpui/src/main.rs:19752-19763`, `rust/apps/dsh-gpui/src/main.rs:20285-20298`, `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:242-247`.
- Reproduction/expected/actual:
  1. Put the composer into adjudicating/submitting/sending, locked, blocked, or upload-denied state.
  1. Drop a file onto the composer seat.
  - Oracle expectation: intakeFiles returns before admission because uploadDenied/locked/machineBusy/addFiles gate fails.
  - Candidate ExternalPaths handlers unconditionally call intake_composer_paths; that method checks session/backend/subagent/image limits but never locked, machine phase, or access denial. The derived can_accept_drop fact has no consumer.
- Impact: Files can enter and upload while the exact UI state says the composer must not accept them.

### APC-015 — medium, new: GPUI attachment intake bypasses the implemented upload concurrency queue and starts every upload immediately
- Oracle refs: `packages/client/ui-conversation/src/client/service.ts:152-168`, `packages/client/ui-conversation/src/client/service.ts:441-462`.
- Candidate refs: `rust/apps/dsh-gpui/src/main.rs:13324-13333`, `rust/crates/client/ui-conversation/src/units/u119a/service.rs:771-797`, `exact-source-identity.txt`.
- Reproduction/expected/actual:
  1. Pick or drop more than two large files/images in an ordinary Session.
  - Oracle expectation: at most maxConcurrentFileUploads (default 2 or host projection) run; remaining drafts queue.
  - Candidate invokes start_composer_attachment_upload inside the per-path loop and each call spawns immediately. The GPUI shell does not use ConversationController, whose queue implements the oracle limit.
- Impact: Large batches overuse network/memory and upload progress ordering/timing does not match the oracle.

## Pass/fail matrix

`pass-fail-matrix.json` has 25 rows: 17 fail/fail-absent rows and 8 pass-static rows. Passing rows include removal/retry event wiring, inline continuable-subagent images, upload repaint, pending admission block, noncontinuable refusal, image-limit precheck, echo-before-serialization, and Escape/backdrop close/focus restore. Failing rows concentrate in picker absence, path-reference substitution, upload operation ownership, access projection, refusal state/copy, focus trapping, drop-gate enforcement, and concurrency.

## Runtime evidence

### Serialized fresh-binary probe

- Manifest/binary verification: `binary-verification.json`; candidate match `True`, sha256 match `True`, built_at `2026-11-29T10:56:56.692688+00:00`, verified `2026-11-29T11:17:27.279481Z`.
- Lock: acquired exclusively through `/tmp/dsh53-runtime-lock` at `2026-11-29T11:17:27.281251Z`; owner/pid was written while held and released at `2026-11-29T11:17:39.421039Z` after process termination. Earlier observed foreign owners were never stolen; observations are in `runtime-results.json`.
- Launch: `/Users/devin/dsh-fleet53-runtime/dsh-gpui`, pid `88699`, launched `2026-11-29T11:17:27.281413Z`; backend Ready at `2026-11-29T11:17:27.588617Z`; process ended by controlled SIGTERM (`process_exit: -15`); temporary runtime state removed: `True`.
- Screenshots:
- `screenshots/00-backend-ready.png` — 174683 bytes, sha256 `eb717c3d8eccf8713624318b9f596fbd76f606fb10448f28f503d282dc321fb6`, captured `2026-11-29T11:17:28.998086Z`
- `screenshots/00b-after-new-session-click.png` — 172102 bytes, sha256 `0e384786163865735cca1dfe53c30c6c200bbf56ac27e9eaaf606e76e82ef46b`, captured `2026-11-29T11:17:31.270875Z`
- `screenshots/01-after-draft-input-attempt.png` — 177269 bytes, sha256 `fcc24ad743a85b0aa34afa261d7f88553ba75c044e14fed85a31828f262c61c8`, captured `2026-11-29T11:17:33.224557Z`
- `screenshots/02-after-slash-input-attempt.png` — 174683 bytes, sha256 `eb717c3d8eccf8713624318b9f596fbd76f606fb10448f28f503d282dc321fb6`, captured `2026-11-29T11:17:36.808154Z`
- `screenshots/03-after-escape-input-attempt.png` — 174683 bytes, sha256 `eb717c3d8eccf8713624318b9f596fbd76f606fb10448f28f503d282dc321fb6`, captured `2026-11-29T11:17:38.364387Z`

Runtime interaction result: mouse clicks changed visible composer chrome (`00-backend-ready.png` versus `00b-after-new-session-click.png`), so the window/input region was being hit. However, neither AppleScript keystrokes nor direct Unicode `CGEventKeyboardSetUnicodeString` input produced visible text or a slash menu; `01-after-draft-input-attempt.png` still shows the placeholder and `02-after-slash-input-attempt.png`/`03-after-escape-input-attempt.png` are visually unchanged. This is recorded as a **GUI automation limitation**, not as product behavior either way. In particular, runtime screenshots are not used to claim visual picker absence. The decisive picker/upload-access evidence is static exact-source absence: no `fileUploads/upload` in `rust/apps/dsh-gpui` (`candidate-fileupload-access-allgrep.txt`) and no picker registration/render path in the GPUI command tree (`candidate-picker-upload-grep.txt`).


## Artifact map

- `defects.json`: machine-readable defects, classifications, oracle/candidate refs, reproduction.
- `pass-fail-matrix.json`: check-level matrix.
- `mechanical-comparison.json`: exact boolean source checks.
- `exact-source-identity.txt`: fleet52/candidate blob identity and central diff scope.
- `rust-*.txt`: exact candidate `git show` excerpts with line numbers.
- `oracle-*.txt`: oracle HEAD excerpts with line numbers.
- `binary-verification.json`, `runtime-results.json`, `logs/runtime-actions.jsonl`, `screenshots/`: runtime freshness/lock/launch/screenshot evidence.
- `commands.txt`: exact command/probe log.
