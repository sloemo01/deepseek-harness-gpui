# fleet50 upload-gates-retry-residual evidence

Lane: `upload-gates-retry-residual`  
Exact candidate: `2af33fae601a4cfcadca2582fa313f4737286564`  
TypeScript oracle checkout read: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Result: **fail** — 10 exact oracle-visible defects. Runtime was a limited verified-binary launch/no-panic smoke, but the decisive defects are static control-flow divergences at the exact commit.

## Anti-staleness / mechanical revalidation

This is not copied from fleet45. Exact candidate blobs were read with `git show 2af33fae601a4cfcadca2582fa313f4737286564:path`; the mutable parent checkout was not used as source evidence and was not edited or switched.

`static-mechanical-checks.json` records exact hashes and needle lines. Important architecture change:

- `service.rs`, `apply.rs`, `upload_host.rs`, and `upload_http.rs` are byte-identical to fleet48/fleet45.
- `input_bar.rs` changed, but the input decision still consumes owner facts correctly.
- `main.rs` changed substantially. The active GPUI shell no longer consumes `u119a::ConversationController`; exact `git grep` evidence is in `excerpts/exact-git-grep-u119a-consumption.txt`. Uploads are now owned by `NativeComposerAttachment` code in `rust/apps/dsh-gpui/src/main.rs`.
- Therefore fleet45's service-level D2/D3/D5 conclusions were revalidated against the active native path rather than copied. The dead u119a implementation still contains old divergent code, but it is not counted as a separate active GPUI defect.

## Runtime freshness / serialization

The manifest was absent during the early static-analysis polls at `2026-11-29T08:43:56Z`, `2026-11-29T08:47:42Z`, and `2026-11-29T08:51:14Z`, but appeared before the final runtime attempt. `binary-verification.json` records that `/Users/devin/dsh-fleet50-runtime/build-manifest.json` described exact candidate `2af33fae601a4cfcadca2582fa313f4737286564`, built at `2026-11-29T08:54:13.563823+00:00`; `dsh-gpui` sha256/size matched `80f54590a62bf7b1de56a4bc7c7ec55eb0a0d49597e6c73cc76faaa569e3f08f` / 59251584 bytes.

The lane acquired `/tmp/dsh50-runtime-lock` at `2026-11-29T09:03:23Z`, launched the verified `dsh-gpui` at `2026-11-29T09:03:23.682707Z`, observed `backend Ready` at `2026-11-29T09:03:24.039902Z`, captured four window screenshots between `09:03:25` and `09:03:30`, then killed the process tree, removed `/tmp/dsh50-upload-gates-runtime`, and released the lock. The process stayed alive and stderr contained no panic. See `runtime-summary.json`, `logs/runtime-actions.jsonl`, `logs/dsh-gpui.stderr.log`, and `screenshots/`.

Runtime limitation: the scripted Cmd+N/type/Enter keyboard probe did not visibly reach the composer. All four screenshots are byte-identical and `/file` is absent even in `03-after-enter-file-command.png`. Thus runtime is a limited launch/no-panic smoke only; it does not confirm or refute the File-picker behavior. The reported defects are exact static control-flow divergences rather than runtime extrapolations.

## Fixed or still-passing surfaces

- **Low-level Host upload gates remain passing.** Exact candidate `upload_host.rs` is byte-identical to fleet48/fleet45. It keeps exact `SessionKey` ownership (`upload_host.rs:31-46`), exact-session staged receipt tables and rollback (`upload_host.rs:160-230`), image byte caps, and subagent refusal `subagent/attachment-invalid` (`upload_host.rs:560-590`).
- **Raw HTTP gates remain passing.** `upload_http.rs` is byte-identical and keeps POST-only 405/`allow: POST`, octet-stream-or-415, required `sessionId` 400, JSON result envelope, and `cache-control: no-store` (`upload_http.rs:70-110`).
- **Non-continuable subagent intake is now refused.** `main.rs:13056-13072` detects a non-continuable child and returns `attachment.dropBlocked` before intake. This fixes the non-continuable half of fleet45 D7.
- **Continuable subagent image semantics are fixed in the active path.** `main.rs:13115-13155` computes `ordinary_session`; an image in a non-ordinary Session is `inline` and does not start a Host upload. This fixes fleet45 D6.
- **Non-ready ordinary attachments are not silently inlined in the active path.** `NativeComposerAttachment::ready()` requires inline or receipt plus no upload/failure (`main.rs:1381-1396`); `composer_prompt_attachment_parts` filters on `ready()` (`main.rs:13267-13288`). The old u119a non-ready fallback is not consumed by `dsh-gpui`. Fleet45 D2 is therefore fixed in the active GPUI path.
- **Upload-held send behavior remains present.** `composer_uploads_pending` (`main.rs:13258-13265`) blocks admission before prompt submission (`main.rs:13386-13396`), and the input unit still has the oracle-like `UploadsHeld` ordering (`input_bar.rs:420-450`).
- **Prompt acceptance racing remains present.** The candidate still races an `on_accept` channel against the prompt completion (`main.rs:13423-13470`). This is the fixed part of the acceptance lifecycle; retirement ownership is separately defective below.

## Defects

### F50-D1 — prompt/cancel owner access remains hardcoded (major; fleet45 D1 residual)

Exact candidate `main.rs:18837-18838` still writes:

```rust
prompt_denied: false,
cancel_denied: false,
```

Oracle `InputBar.tsx:63-64` reads live `useAccess('session/prompt')` and `useAccess('session/cancel')`; README oracle contract at `packages/client/ui-conversation/README.md:103` says Send/Stop disappear when those answers are false. The Rust input unit would honor the facts (`input_bar.rs:238-245`), but the shell never populates them.

Reproduction: connect as a peer whose Session access snapshot excludes `session/prompt` or `session/cancel` (for example a read-only shared viewer). Oracle hides Send/Stop. GPUI still shows them and relies on Host rejection after the gesture.

### F50-D2 — file intake ignores upload access, locked, and machine-busy gates (major; fleet45 D7 residual/changed plus fixed-access regression)

Oracle intake refuses before insertion when `uploadDenied || locked || machineBusy || noncontinuable subagent` (`InputBar.tsx:248-249`), and `canAcceptDrop` repeats those gates (`InputBar.tsx:277`). `fileUploads/upload` is a live access answer (`InputBar.tsx:65`).

Candidate facts synthesize upload denial locally instead of reading access: `main.rs:18839-18840`. Exact `main.rs` contains no `fileUploads/upload` marker at all. Worse, the outer external-path drop handlers call `intake_composer_paths` directly (`main.rs:19507-19516`, `main.rs:20075-20084`), and that method checks only session/backend presence and non-continuable-child status (`main.rs:13034-13072`). It does not check remote upload denial, locked, or machine-busy state.

Reproduction: use a principal denied `fileUploads/upload`, or a locked/machine-busy composer, then drop a file. Oracle offers no intake; GPUI stages/upload-attempts it. Host authorization may reject the upload, but the oracle-visible intake gate is wrong.

### F50-D3 — File command no longer opens the native picker (major; new regression / fleet45 D7 changed)

Oracle registers the File command action at `apply.ts:304-310`; its callback opens the composer's file dialog and availability follows `canAcceptDrop` (`view-binding.ts:109-117`, README `ui-conversation/README.md:101`).

Fleet48 had a direct special case: `command.name == "file"` removed the trigger text and called `pick_composer_files`. Exact candidate `main.rs:12209-12229` has no file special case. It either inserts `/file ` as an ordinary input command or executes `/file`; exact candidate `main.rs` contains no `prompt_for_paths`/`PathPromptOptions` composer picker call. The exact-candidate Rust Web assembly shows the intended client-owned contribution: `browser_app.rs:9290-9301` inserts a local File row with action `pick-file`; GPUI has no equivalent.

Reproduction: open slash menu and choose File, or type `/file` and submit. Oracle opens the picker. GPUI does not open a picker and instead treats File as an ordinary Host command path.

### F50-D4 — retry supersession has no error-state guard, cancellation, or operation identity (major; fleet45 D3 residual/changed)

Oracle `retryFileUpload` refuses unless the row is still `error` (`service.ts:360-363`). Every upload gets a new `AbortController`; progress and settlement return unless the current operation controller is identical (`service.ts:382-396`, `service.ts:414-430`).

Candidate `retry_composer_attachment` (`main.rs:13209-13245`) does not verify the row is failed, reuses the same attachment id, starts another independent task, and does not cancel/token the old one. Progress and settlement events carry only `id` (`main.rs:13172-13198`) and are applied to the current row without an operation generation (`main.rs:7157-7201`).

Reproduction: produce a failed upload row, then deliver two retry gestures/events for the same id in quick succession before the rail settles. The first and second upload tasks both target the same id. A late progress or settlement event from the superseded first task overwrites the newer row. Oracle drops stale callbacks by controller identity.

### F50-D5 — removal/session switch does not abort in-flight uploads and disposal is non-quiescent (major; fleet45 D5 residual/changed)

Oracle removal aborts active transport work (`service.ts:517-541`), and controller disposal aborts then awaits `Promise.allSettled` before clearing (`service.ts:194-205`). The README oracle contract at line 147 states removing a draft skips queued transfer or aborts active transport.

Candidate removal only retains other rows (`main.rs:13202-13207`); session reconciliation only clears the vector (`main.rs:12952-12965`). `upload_composer_path` passes `None` as the cancellation token to both `upload_image` and `upload` (`main.rs:1461-1481`). There is no abort handle or join/quiescence owner.

Reproduction: drop a large file, then remove it or switch Session while the upload is active. Oracle aborts the transport. GPUI continues the network upload in a detached Tokio task and may stage a Host receipt for a file the user removed.

### F50-D6 — echo-retirement attachment ownership remains absent (minor-major; fleet45 D4 residual)

Oracle `sendSession` keeps attachments registered until echo retirement. `onRetire` distinguishes observed retirement, accepted-unobserved retirement, and pre-acceptance retirement (`service.ts:285-319`); observed retirement hands image previews into the durable cache (`service.ts:590-620`).

Candidate `begin_text_submission` still passes `on_retire: None` (`main.rs:1678-1684`). After admission the shell clears ready composer attachments immediately (`main.rs:13491-13502`). There is no observed/unobserved retirement transaction or admitted-attachment handoff.

Reproduction: submit an attachment prompt and let the Host accept it. Oracle settles attachment ownership at echo retirement; GPUI drops ownership at acceptance and cannot implement the oracle retirement semantics.

### F50-D7 — inline-image serialization failure can orphan the local submission echo (major; new)

Oracle registers the echo before serialization but explicitly calls `submission.abandon()` when serialization fails (`service.ts:303-310`).

Candidate registers the echo in `begin_text_submission` (`main.rs:1678-1684`) but reduces the returned handle to request id/session/content in `ComposerPromptSubmission` (`main.rs:1690-1718`). Inline image bytes are read only later inside `submit_composer_prompt` (`main.rs:1730-1737`). Exact candidate `main.rs` contains no `.abandon()` call. If the file read fails before `session.prompt` is invoked, the registered echo has no retirement path.

Reproduction: in a continuable subagent Session, drop an image, move/delete the source file, then press Send. GPUI registers the echo, fails reading the file, reports prompt failure, and leaves the pending submission echo behind. Oracle abandons/retires it.

### F50-D8 — upload FIFO/concurrency policy is bypassed (major; fixed-surface regression)

Oracle queues upload tasks FIFO and `pumpFileUploads` enforces the live `maxConcurrentFileUploads` snapshot (`service.ts:445-460`); README line 147 documents the FIFO background-upload queue and default of two active transports.

Candidate intake loops over files and immediately calls `start_composer_attachment_upload` for each (`main.rs:13121-13156`). Each call independently spawns a Tokio task (`main.rs:13184-13199`). Exact candidate `main.rs` has no `maxConcurrentFileUploads`, `max_concurrent_file_uploads`, or upload-queue marker.

Reproduction: drop several large files in one batch. Oracle starts at most the configured number and queues the rest. GPUI starts all uploads concurrently, ignoring deployment policy.

### F50-D9 — acceptance clears ready attachments that were never captured in the prompt (major; new)

Oracle `sendSession` resolves the submitted attachment ids up front and carries those exact attachments through the acceptance/retirement transaction (`service.ts:240-319`). README line 147 describes the draft, **its** attachments, occurrence table, and undo history clearing in one transaction only after Host acceptance.

Candidate `composer_prompt_attachment_parts` converts currently ready rows into content parts but does not retain their ids in `ComposerPromptSubmission` (`main.rs:13267-13288`, `main.rs:1690-1718`). On acceptance the shell calls `clear_ready_composer_attachments` (`main.rs:13494-13503`), which retains only non-ready rows (`main.rs:13249-13256`). It does not know which attachments belonged to the accepted prompt.

Reproduction: upload attachment A and send a prompt. While admission is pending, drop small attachment B (the outer drop path currently bypasses the sending/locked gate) or switch Session and attach B. If B becomes ready before the first prompt is accepted, acceptance clears B even though B was never submitted. In a successor Session with the same draft text (especially the empty text of an attachment-only send), the draft equality check does not prevent the cross-session loss.

### F50-D10 — cross-session draft attachments are cleared instead of moved/rebound (major; fixed-surface regression)

Oracle `moveDraft` transfers an idle draft and its attachment ids to the destination input shell, then calls `rebindDraftFiles`; ordinary Sessions stage image uploads while continuable subagent images travel inline (`apply.ts:371-389`, `service.ts:373-379`). The service contract explicitly retains upload ownership across Session navigation until completion or explicit removal (`service.ts:326-329`).

Candidate `reconcile_composer_attachment_session` only compares the active Session id and clears `composer_attachments` (`main.rs:12952-12965`). Exact candidate `main.rs` has no `moveDraft`/`rebindDraftFiles` equivalent. Navigating from Session A to Session B with an unsubmitted attachment loses the attachment and its upload state instead of moving/rebinding it.

## fleet45 overlap classification

| fleet45 item | fleet50 classification |
|---|---|
| D1 prompt/cancel access | **residual** as F50-D1 |
| D2 non-ready image service inline | **fixed in active GPUI path**; dead u119a copy remains divergent but unconsumed |
| D3 stale retry progress | **residual/changed** as F50-D4 |
| D4 echo retirement ownership | **residual** as F50-D6 |
| D5 disposal quiescence | **residual/changed** as F50-D5 |
| D6 continuable-subagent image staging | **fixed** |
| D7 non-continuable/picker intake gates | **changed**: non-continuable refusal fixed; locked/busy/access gates residual as F50-D2 and picker regression new as F50-D3 |
| fixed fileUploads/upload access | **regressed** inside F50-D2 |
| fixed upload concurrency behavior | **regressed** as F50-D8 |
| fixed cross-session draft movement | **regressed** as F50-D10 |
| new at fleet50 | F50-D3, F50-D7, F50-D8, F50-D9, F50-D10 |

Full machine matrix: `pass-fail-matrix.json`. Defect details: `defects.json`.
