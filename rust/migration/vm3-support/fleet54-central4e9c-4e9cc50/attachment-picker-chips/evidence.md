# fleet54 lane attachment-picker-chips — central 4e9cc501 revalidation

Candidate: `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057` (direct central `gpui-rust-rewrite` snapshot).  
Oracle: TypeScript/React `/Users/devin/repos/deepseek-harness` at HEAD `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.  
Method: exact-candidate `git show`/`git grep` static extraction, mechanical oracle comparison, binary-manifest verification, and a serialized runtime probe attempt. No mutable parent-checkout source was evidence; no product source was edited.

## Verdict

**Fail: 11 open defects.** Fleet45 overlap: **4 fixed, 9 residual/changed, 0 stale**; **2 defects first reported as new in fleet53 remain open** (APC-014, APC-015). The post-fleet53 central additions named in the lane brief do not remediate this lane: every principal `rust/crates/client` attachment/conversation/upload file and the GPUI attachment intake/upload/submission blocks are byte-identical to fleet53 (`exact-source-identity.json`).

Runtime status: **blocked by the shared mkdir lock** through termination of this lane attempt at 2026-11-29T11:57:20Z. The correct fresh binary was verified but no candidate process was launched without the lock. See `runtime-results.json`; screenshots are intentionally absent rather than stale. Static findings are exact-source mechanical findings, not copied fleet53 conclusions.

## Binary and runtime freshness

- `manifest_candidate_commit`: `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057`
- `binary_built_at`: `2026-11-29T11:33:17.537254+00:00`
- `sha256`: `571c520073f6e8bc1aaa1321e83364e8793bad1cee06ce11ac979b7c0ac911c0`
- `sha256_matches`: `True`
- `size`: `59442784`
- `size_matches`: `True`
- `mtime_utc`: `2026-11-29T11:33:17.409582Z`
- `manifest_mtime`: `2026-11-29T11:33:17.409582+00:00`
- `mtime_matches_manifest`: `True`
- `verified_at`: `2026-11-29T11:47:51.309787Z`
- Launch time: none (lock not acquired).
- Screenshot time: none (no launch).

## Fixed since fleet45 and still fixed

1. **APC-003 fixed** — continuable-subagent images remain inline: main.rs:13175-13193 computes ordinary_session/inline; main.rs:13455-13483/1716-1735 emits inline image prompt parts; oracle apply.ts:526-528.
1. **APC-004 fixed** — upload-state changes wake the composer: main.rs:6512-6529 drains every 50ms and cx.notify; main.rs:7210-7252 applies progress/settled state.
1. **APC-006 fixed** — non-ready uploads do not silently fall back inline: main.rs:13443-13483 filters ready()/blocks pending admission; main.rs:13455-13483 assembles only ready receipt/inline parts.
1. **APC-013 fixed** — non-continuable subagent intake is refused at owner boundary: main.rs:13118-13132; continuable-child non-image/directories rejected at input_bar.rs:339-345.

## Open defects and exact reproduction

### APC-001 — major, residual: Pathful non-image files upload as chips instead of becoming file-reference mentions; directories silently vanish
- Oracle refs: `packages/client/ui-conversation/src/client/apply.ts:498-528`.
- Candidate refs: `rust/apps/dsh-gpui/src/main.rs:13133-13216`; `rust-main-attachment-excerpt.txt`.
- Reproduction/expected/actual:
  1. In an ordinary desktop Session, drop or otherwise admit /tmp/notes.pdf.
  1. Oracle expectation: insert an @/tmp/notes.pdf file mention and do not create an upload chip.
  1. Candidate: every non-directory path is converted to NativeComposerAttachment and non-inline items start an upload; no ReferenceInsert/path-mention branch exists.
  1. Drop a directory. Oracle expectation: insert a folder reference or a visible refusal; candidate executes `if path.is_dir() { continue; }`, producing no chip, mention, or error.
- Impact: Users unknowingly upload potentially sensitive local files rather than referencing paths; directory intake is invisible.
- Revalidation note: The candidate now has agent-scoped @ file-reference completion (`main.rs:12376-12547`), but external-path intake does not call that reference path; this is not a fix.

### APC-002 — major, residual/changed (fleet45 row existed but bypassed its gate; current row/picker feature is missing entirely): The oracle File slash action and native file picker are absent; intake is effectively external-drop-only
- Oracle refs: `packages/client/ui-conversation/src/client/apply.ts:302-311`; `packages/client/ui-conversation/src/client/input/facade.ts:749-760`; `packages/client/ui-conversation/src/client/input/editor/view-binding.ts:109-117`; `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:522-529`.
- Candidate refs: `rust/apps/dsh-gpui/src/main.rs:12083-12121`; `rust/apps/dsh-gpui/src/main.rs:12794-12929`; `rust/apps/dsh-gpui/src/main.rs:13596-13620`; `candidate-negative-grep.txt`.
- Reproduction/expected/actual:
  1. Open an ordinary Session composer and activate the plus/command menu (or type / at leading position).
  1. Oracle expectation: a File row whose availability mirrors the mounted picker and whose action opens the native file dialog.
  1. Candidate: rows come from remote commands/list plus skills only; no client-side File registration, picker binding, hidden/native file input, prompt_for_paths usage, or pick_files caller exists in dsh-gpui.
- Impact: Mouse/keyboard users cannot deliberately pick files through the oracle UI contract.
- Revalidation note: Rust browser code has a File contribution, but dsh-gpui does not use browser_app; negative grep evidence is scoped to the GPUI shell.

### APC-005 — major, residual/changed/narrowed (stale-retry event clobbering is mostly latent because retry is only exposed after settle; in-flight removal cancellation remains fully reproducible): Removing a composer chip does not cancel its in-flight upload; no cancellation owner or operation token exists
- Oracle refs: `packages/client/ui-conversation/src/client/service.ts:382-443`; `packages/client/ui-conversation/src/client/service.ts:514-529`.
- Candidate refs: `rust/apps/dsh-gpui/src/main.rs:1444-1479`; `rust/apps/dsh-gpui/src/main.rs:13222-13269`; `rust/apps/dsh-gpui/src/main.rs:7210-7252`; `rust/crates/client/file-upload/src/units/u167a/client.rs:145-209`.
- Reproduction/expected/actual:
  1. Pick or drop a large file in an ordinary Session so its chip remains in Loading.
  1. Click the chip removal control before upload completion.
  1. Oracle expectation: dropUpload deletes the operation and aborts its AbortController, stopping the network operation.
  1. Candidate: remove_composer_attachment only retains rows with a different id. start_composer_attachment_upload never stores a task/cancellation token, and upload_composer_path passes `None` for the supported cancellation parameter, so the upload continues invisibly after the chip disappears.
  1. A late settled event then has no row to update, but the sensitive bytes have already left the machine; if the same attachment id is retried, events carry only the id and no generation/token.
- Impact: Removal does not mean cancellation: network/memory use continues and a user may believe they prevented upload of a sensitive file while it is still uploaded.
- Revalidation note: The exact fleet53 stale-progress retry reproduction was re-evaluated: because Retry is exposed only after the first settled event, that portion is not independently user-reproducible in the normal path. The cancellation defect is still major and open.

### APC-007 — major, residual: Attachment submission lacks next-paint/onRetire settlement, and pre-prompt serialization failure can strand the pending echo
- Oracle refs: `packages/client/ui-conversation/src/client/service.ts:221-230`; `packages/client/ui-conversation/src/client/service.ts:285-319`; `packages/client/ui-conversation/src/client/service.ts:597-617`.
- Candidate refs: `rust/apps/dsh-gpui/src/main.rs:1657-1684`; `rust/apps/dsh-gpui/src/main.rs:1708-1752`; `rust/apps/dsh-gpui/src/main.rs:13484-13572`; `rust/crates/api/session-controller/src/units/u003/session.rs:410-452`; `rust/crates/api/session-controller/src/units/u003/session.rs:1637-1677`.
- Reproduction/expected/actual:
  1. In a continuable subagent, admit an inline image, then delete or rename its source file before submitting.
  1. Submit the composer.
  1. Oracle expectation: serialization failure abandons the pending echo and surfaces the error.
  1. Candidate: begin_text_submission calls session.begin_submission but copies only request_id into ComposerPromptSubmission; the SubmissionHandle is dropped without abandon(). submit_composer_prompt can fail in tokio::fs::read before session.prompt, so no retire_failed_submission/on_retire path runs.
  1. For successful serialization, oracle waits one paint and uses onRetire observed/unobserved settlement; candidate passes `on_retire: None` and merely clears ready rows after admission.
- Impact: A missing/unreadable inline image can leave a permanent pending echo and attachment ownership unsettled; successful submissions also skip the exact paint/retirement lifecycle.
- Revalidation note: u003/session.rs is byte-identical to fleet53 (exact-source-identity.json), so scoped prompt/upload backend work did not remediate this consumer defect.

### APC-008 — major, residual: Shared/free prompt and cancel access states are hardcoded out of the input bar
- Oracle refs: `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:60-66`.
- Candidate refs: `rust/apps/dsh-gpui/src/main.rs:18955-18964`; `candidate-negative-grep.txt`.
- Reproduction/expected/actual:
  1. Open a shared/free Session view whose access frame omits session/prompt or session/cancel.
  1. Oracle expectation: Send or Stop is omitted rather than merely failing later.
  1. Candidate hard-codes `prompt_denied: false` and `cancel_denied: false` in InputBarFacts; no useAccess/remoteAccess projection exists in dsh-gpui.
- Impact: Read-only/shared viewers see actions they cannot perform and receive late failures rather than correct chrome.
- Revalidation note: The new BrowserSnapshot access map at main.rs:2131-2200 covers sidebar rows only; it does not feed composer InputBarFacts.

### APC-009 — minor, residual/latent (subordinated to APC-002 because the row is absent): File row presentation data remains incomplete/dead: no localized input.file label or paperclip glyph
- Oracle refs: `packages/client/ui-conversation/src/client/apply.ts:304-310`; `packages/client/ui-commands/tests/service.client.spec.ts:407`.
- Candidate refs: `rust/apps/dsh-gpui/src/main.rs:12803-12829`; `rust/apps/dsh-gpui/src/main.rs:12850-12929`.
- Reproduction/expected/actual:
  1. Cause a command named file to appear in the candidate slash catalog (or inspect the implemented presentation table).
  1. Oracle expectation: localized File label, paperclip icon, Add section.
  1. Candidate includes file in Add-section ordering but excludes it from the localized-label and glyph matches, so it would render lowercase `file` without the paperclip affordance.
- Impact: Even if a host command named file appears, its presentation is not the oracle File action.

### APC-010 — major, residual: Refusal/failure explanations never reach chips; every failure is retryable; refusal UI has no click-to-pin; failed-upload hold copy is wrong
- Oracle refs: `packages/client/ui-conversation/src/client/service.ts:423-428`; `packages/client/ui-attachment/src/client/ComposerAttachments.tsx:87-109`; `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:118-122`.
- Candidate refs: `rust/apps/dsh-gpui/src/main.rs:1377-1384`; `rust/apps/dsh-gpui/src/main.rs:1476-1479`; `rust/apps/dsh-gpui/src/main.rs:13031-13064`; `rust/apps/dsh-gpui/src/main.rs:13443-13453`; `rust/crates/client/file-upload/src/units/u167a/client.rs:363-392`; `rust/crates/client/ui-attachment/src/units/u146a/view.rs:688-713`; `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:379-415`.
- Reproduction/expected/actual:
  1. Force a Host attachment refusal such as an image dimension/type violation.
  1. Oracle expectation: upload state carries reason; chip shows localized refusal, is non-retryable for a refusal, and click/tap pins the explanation.
  1. Candidate file-upload parser preserves RemoteError details, but upload_composer_path collapses business failure to `error.message`; NativeComposerAttachment has only a plain failure string, upload_state marks every failure retryable, and sync_composer_attachment_view explicitly sets image projection.refusal=None.
  1. Press Enter while the failed row remains. Oracle names uploadFailed/refusal; candidate always uses file.stillUploading.
- Impact: Users cannot distinguish permanent host refusals from transient failures and receive misleading still-uploading copy.
- Revalidation note: The localized attachment_error_text helper exists in u119c/input_bar.rs:379-415 but has no caller.

### APC-011 — minor, residual: Preview lightbox focus goes to the container and has no close-control initial focus or Tab trap
- Oracle refs: `packages/client/ui-primitives/src/ImageLightbox.tsx:40-72`.
- Candidate refs: `rust/crates/client/ui-attachment/src/units/u146a/view.rs:313-336`; `rust/crates/client/ui-attachment/src/units/u146a/view.rs:1391-1460`.
- Reproduction/expected/actual:
  1. Open an image preview from a composer chip.
  1. Inspect initial focus and press Tab.
  1. Oracle expectation: close control initially focused and Tab trapped while modal; Escape/backdrop close and opener focus restore.
  1. Candidate focuses preview_focus attached to the full-screen container; Escape/backdrop/close and opener restore exist, but there is no close-button focus or Tab trap.
- Impact: Keyboard users can lose the modal control position or tab behind the lightbox.

### APC-012 — major, residual: fileUploads/upload Session-scope access is not projected or enforced in composer intake facts
- Oracle refs: `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:60-66`; `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:247-277`; `packages/client/ui-session/src/client/index.ts:155-156,630-637`.
- Candidate refs: `rust/apps/dsh-gpui/src/main.rs:18959-18964`; `candidate-negative-grep.txt`.
- Reproduction/expected/actual:
  1. Open a shared/free Session whose Session resource omits fileUploads/upload.
  1. Oracle expectation: file intake is absent/disabled exactly.
  1. Candidate upload_denied is only `!session_present || non-continuable subagent`; no dsh-gpui code consults fileUploads/upload or a remote-access source.
  1. Conversely, a Session-scoped grant cannot enable intake through the oracle access rule.
- Impact: Upload admission chrome diverges from shared/free authorization and depends on late backend rejection.

### APC-014 — major, new (first reported in fleet53; still open): External-path drop admission bypasses the live locked/machine-busy/upload gate
- Oracle refs: `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:247-277`.
- Candidate refs: `rust/apps/dsh-gpui/src/main.rs:13096-13220`; `rust/apps/dsh-gpui/src/main.rs:19752-19763`; `rust/apps/dsh-gpui/src/main.rs:20286-20299`; `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:242-247`.
- Reproduction/expected/actual:
  1. Put the composer into adjudicating/submitting/sending, locked, blocked, or upload-denied state.
  1. Drop a file onto the hero or docked composer seat.
  1. Oracle expectation: intakeFiles returns before admission because uploadDenied/locked/machineBusy/addFiles gate fails.
  1. Candidate ExternalPaths handlers unconditionally call intake_composer_paths; that method checks session/backend/subagent/image limits but never locked, machine phase, blocked, or access denial. The derived can_accept_drop fact has no consumer.
- Impact: Files can enter and upload while the exact UI state says the composer must not accept them.

### APC-015 — medium, new (first reported in fleet53; still open): GPUI attachment intake bypasses the implemented upload concurrency queue and starts every upload immediately
- Oracle refs: `packages/client/ui-conversation/src/client/service.ts:152-168`; `packages/client/ui-conversation/src/client/service.ts:448-459`.
- Candidate refs: `rust/apps/dsh-gpui/src/main.rs:13181-13216`; `rust/apps/dsh-gpui/src/main.rs:13222-13261`; `rust/crates/client/ui-conversation/src/units/u119a/service.rs:771-913`; `candidate-negative-grep.txt`.
- Reproduction/expected/actual:
  1. Pick or drop more than two large files/images in an ordinary Session.
  1. Oracle expectation: at most maxConcurrentFileUploads (default 2 or host projection) run; remaining drafts queue.
  1. Candidate invokes start_composer_attachment_upload inside the per-path loop and each call spawns immediately. The GPUI shell does not use ConversationController or pump_file_uploads, whose queue implements the oracle limit.
- Impact: Large batches overuse network/memory and upload progress ordering/timing does not match the oracle.

## Pass/fail matrix

See `pass-fail-matrix.json` (27 rows). Narrow passes include inline continuable-child images, repaint draining, ready-only prompt assembly, non-continuable-child refusal, image-limit precheck, remove/retry event wiring, Escape/backdrop lightbox close, agent-scoped `@` file-reference completion, and agent-scoped staged receipt resolution/binding. These passes do not overcome the open picker/chip/admission defects.

## Key artifacts

- `defects.json`
- `pass-fail-matrix.json`
- `mechanical-comparison.json`
- `exact-source-identity.json`
- `candidate-negative-grep.txt`
- `rust-main-attachment-excerpt.txt`
- `rust-input-bar-excerpt.txt`
- `rust-ui-attachment-excerpt.txt`
- `rust-service-queue-excerpt.txt`
- `rust-upload-admission-excerpt.txt`
- `rust-upload-host-excerpt.txt`
- `rust-file-upload-client-excerpt.txt`
- `oracle-attachment-excerpts.txt`
- `binary-verification.json`
- `runtime-results.json`
- `commands.txt`

## Runtime-lock log

The lane never stole `/tmp/dsh54-runtime-lock` and launched zero candidate processes. Observed serialized owners were `bash-jobs-lifecycle-residual` (11:42:15Z), `workspace-relaunch-autoselect-rpc` (11:51:51Z), `runtime-smoke-version-preview` (11:52:54Z), `hero-session-list-visual` (11:53:11Z), `right-sidebar-panels-residual` (11:53:39Z), and `terminal-basic-lifecycle-residual` (11:54:35Z). The lane waiter raced only with `mkdir` (never deletion/stealing), was terminated at 11:57:20Z while `terminal-basic-lifecycle-residual pid=28169` still owned the lock, and its temporary runtime state was removed. The waiter poll was tightened only for fair mkdir acquisition; it did not alter lock ownership semantics.
