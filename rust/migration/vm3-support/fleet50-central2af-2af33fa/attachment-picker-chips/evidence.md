# attachment-picker-chips validation evidence

## Scope and provenance
- Lane: `attachment-picker-chips` — picked files, chips, preview/removal, upload admission, exact UI states.
- Candidate: `2af33fae601a4cfcadca2582fa313f4737286564` (direct central `gpui-rust-rewrite` snapshot), commit timestamp `2026-11-29 00:37:51 -0800`, subject `Keep browser resize observers safe across session navigation`.
- TypeScript oracle checkout: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.
- Static candidate evidence used only `git show 2af33fae601a4cfcadca2582fa313f4737286564:<path>`; the mutable parent checkout was not used as evidence.
- fleet45 was used only as an overlap index. Every defect/pass below was rechecked mechanically against exact candidate source. Relevant exact excerpts are `candidate-*.txt`, `oracle-*.txt`, and `exact-source-grep.txt`.

## Runtime freshness and serialization
- Manifest candidate: `2af33fae601a4cfcadca2582fa313f4737286564`; built at `2026-11-29T08:54:13.563823+00:00`.
- Verified `dsh-gpui` sha256 `80f54590a62bf7b1de56a4bc7c7ec55eb0a0d49597e6c73cc76faaa569e3f08f`, size `59251584`, mtime `2026-11-29T08:54:13.474275Z` at `2026-11-29T08:55:20.103810Z`; all matched the fleet50 manifest.
- The lane never stole `/tmp/dsh50-runtime-lock`. First serialized attempt observed owners `hero-session-list-visual` then `memory-payload-node-attribution` and timed out. A retry with a 300s mkdir wait also timed out after observing serialized owners including memory-payload-node-attribution, sync-session-multiclient-residual, workspace-ownership-race, commands-catalog-residual, stop-click-cancel-residual, and memory-base-light. No GUI process was launched, no screenshots exist, and `/tmp/dsh50-attachment-picker-runtime` was removed. Final status: `blocked-shared-runtime-lock-active`.

## Mechanical comparison summary
The oracle behavior remains highly specific: desktop pathful non-images become `@/path` references; the File row is a live client contribution backed by `canPickFiles`; upload state is operation-token owned; host refusals keep structured reason/retryability and exact admission copy; echo ownership includes abandon/retire settlement; and Session-scoped access controls Send/Stop/intake. Candidate 2af33fae substantially rewrote the GPUI composer. It fixed subagent inline-image admission, non-continuable-child rejection, upload repaint wake, and upload submission holding, but it also removed the GPUI picker integration entirely and still fails the exact classification/access/retry/refusal/echo/removal contracts.

## Defect inventory
### F50-APC-001 — GPUI slash menu has no File picker contribution at all
- Severity/status/fleet45 overlap: `major` / `open` / `changed (subsumes/changes APC-002 and APC-009)`.
- Oracle expectation: A client-side file contribution is visible only when inputHub.canPickFiles(sessionId) is live; it uses localized input.file, IconPaperclipOutlineRegular, Add-section ordering, and dispatch rechecks availability before opening the native file input.
- Candidate actual: dsh-gpui builds the slash menu only from commands/list plus skills. It has no local file contribution, no prompt_for_paths/pick_files call, and Enter on a row only inserts or executes a host command. The only file references left in main.rs are ordering/section special cases. The same commit's Rust web client does synthesize a file row, showing the GPUI integration is missing rather than intentionally removed.
- Oracle refs: `packages/client/ui-conversation/src/client/apply.ts:302-310`; `packages/client/ui-commands/src/client/service.ts:238-259`; `packages/client/ui-conversation/src/client/input/editor/view-binding.ts:109-117`; `packages/client/ui-commands/tests/service.client.spec.ts:395-408`
- Candidate refs: `rust/apps/dsh-gpui/src/main.rs:12021-12058`; `rust/apps/dsh-gpui/src/main.rs:12209-12229`; `rust/apps/dsh-gpui/src/main.rs:12741-12777`; `rust/apps/dsh-gpui/src/main.rs:12859-12867`; `rust/apps/dsh-gpui/src/main.rs:18876-18904`; `rust/crates/client/web/src/browser_app.rs:9290-9301`; `exact-source-grep.txt`
- Reproduction:
  1. Open an ordinary accepting Session composer.
  2. Type / at leading position.
  3. Oracle: File is the first Add row with localized label/paperclip and choosing it opens a picker.
  4. Candidate: no File row exists and no picker can be opened.

### APC-001 — Pathful non-image files and directories are uploaded/skipped instead of inserted as file-reference mentions
- Severity/status/fleet45 overlap: `major` / `open` / `residual`.
- Oracle expectation: On desktop, a picked/dropped non-image with a host path becomes an @/absolute/path reference insertion; directories become folder references. Only pathless files and images enter upload drafts.
- Candidate actual: intake_composer_paths already has absolute PathBuf values, but every non-image ordinary-session file becomes a NativeComposerAttachment and start_composer_attachment_upload. Directories are silently skipped. The exact classify_file_intake helper exists in u121a but is referenced only by its own test.
- Oracle refs: `packages/client/ui-conversation/src/client/apply.ts:506-528`
- Candidate refs: `rust/apps/dsh-gpui/src/main.rs:13071-13154`; `rust/crates/client/ui-conversation/src/units/u121a/apply.rs:563-615`; `exact-source-grep.txt`
- Reproduction:
  1. Drop /tmp/notes.pdf onto an ordinary composer (the same path would be reached through the missing picker).
  2. Oracle: the draft receives @/tmp/notes.pdf and no upload chip.
  3. Candidate: a generic file chip appears and the bytes upload; a directory is silently dropped.

### F50-APC-002 — External file intake bypasses the live locked/machine-busy admission gate
- Severity/status/fleet45 overlap: `major` / `open` / `changed/residual APC-002`.
- Oracle expectation: intakeFiles returns without intake when uploadDenied, locked, machineBusy, a non-continuable subagent is present, addFiles is absent, or the batch is empty; canAcceptDrop is the same live conjunction.
- Candidate actual: Both GPUI ExternalPaths drop handlers call intake_composer_paths unconditionally. That method checks only active session/backend, non-continuable child state, and image limits. It never derives or consults locked/machineBusy/can_accept_drop, so a drop during composer submission or another machine-busy/locked state can still create chips and uploads.
- Oracle refs: `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:247-250`; `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:277`
- Candidate refs: `rust/apps/dsh-gpui/src/main.rs:13034-13157`; `rust/apps/dsh-gpui/src/main.rs:19507-19514`; `rust/apps/dsh-gpui/src/main.rs:20075-20082`; `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:242-246`
- Reproduction:
  1. Start a prompt submission or otherwise put the composer in machineBusy/locked state.
  2. Drop a valid PNG before the state settles.
  3. Oracle: intake is refused/no chip. Candidate: intake_composer_paths can still admit and upload it.

### APC-005 — Stale upload progress/settlement from a superseded retry can overwrite current chip state
- Severity/status/fleet45 overlap: `major` / `open` / `residual`.
- Oracle expectation: beginFileUpload aborts the predecessor and every progress/result closure verifies that the operation controller in the table is still the current operation before writing state.
- Candidate actual: GPUI upload callbacks carry only the attachment id. Retry starts a second task for the same id without an operation generation or cancellation token; progress and settled events select by id alone, so late events from the first upload can mutate the replacement state. Removal also cannot invalidate them.
- Oracle refs: `packages/client/ui-conversation/src/client/service.ts:382-415`
- Candidate refs: `rust/apps/dsh-gpui/src/main.rs:13160-13200`; `rust/apps/dsh-gpui/src/main.rs:13209-13247`; `rust/apps/dsh-gpui/src/main.rs:7157-7199`; `rust/apps/dsh-gpui/src/main.rs:1461-1483`
- Reproduction:
  1. Force an upload failure and click retry.
  2. Deliver a late progress or settlement callback from the first operation after retry starts.
  3. Oracle: stale callback is ignored. Candidate: it can overwrite retry progress/ready/error state because both operations share the same id.

### APC-007 — Prompt echo/admission ownership still lacks retire/abandon settlement; pre-prompt serialization failure can strand a pending echo
- Severity/status/fleet45 overlap: `major` / `open` / `residual/changed`.
- Oracle expectation: sendSession registers the pending echo before serialization, waits a paint, passes onRetire, abandons the echo when local serialization fails, and settles/releases attachments through observed/unobserved retirement.
- Candidate actual: The candidate improved ordering: begin_text_submission registers before submit_composer_prompt reads inline bytes. But it passes on_retire: None, drops the returned SubmissionHandle, never calls abandon when inline-image reading/encoding fails before Session.prompt, and merely clears ready draft chips after acceptance. Since Session.prompt is never reached on a local serialization error, its failure retirement path cannot run.
- Oracle refs: `packages/client/ui-conversation/src/client/service.ts:285-319`
- Candidate refs: `rust/apps/dsh-gpui/src/main.rs:1666-1693`; `rust/apps/dsh-gpui/src/main.rs:1719-1761`; `rust/apps/dsh-gpui/src/main.rs:13392-13435`; `rust/apps/dsh-gpui/src/main.rs:13494-13508`; `rust/crates/api/session-controller/src/units/u003/session.rs:156-164`; `rust/crates/api/session-controller/src/units/u003/session.rs:1636-1677`
- Reproduction:
  1. In a continuable subagent, admit an inline image, then delete/rename its source file before submitting.
  2. Submit the composer.
  3. Oracle: serialization failure abandons the pending echo and surfaces the error. Candidate: the echo can remain pending because the SubmissionHandle is dropped and no abandon/retire path runs.

### APC-008 — Session prompt/cancel access decisions are not projected into Send/Stop chrome
- Severity/status/fleet45 overlap: `major` / `open` / `residual`.
- Oracle expectation: useAccess(session/prompt)===false hides Send and useAccess(session/cancel)===false hides Stop for the bound Session resource.
- Candidate actual: InputBarFacts still hard-code prompt_denied: false and cancel_denied: false for every session, so the exact shared/free chrome omissions cannot occur.
- Oracle refs: `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:60-66`
- Candidate refs: `rust/apps/dsh-gpui/src/main.rs:18837-18838`
- Reproduction:
  1. Open a shared/free Session view whose access frame omits session/prompt or session/cancel.
  2. Oracle: the corresponding Send/Stop control is absent. Candidate: the facts are hard-coded allowed.

### APC-012 — fileUploads/upload is not checked on the bound Session resource (and is not checked at all in GPUI intake facts)
- Severity/status/fleet45 overlap: `major` / `open` / `residual/changed`.
- Oracle expectation: InputBar uses the Session-scope useAccess hook; ui-session resolves it as remoteAccess.source(session, sessionId, action). A shared/free Session grant/denial for fileUploads/upload therefore controls file intake exactly.
- Candidate actual: main.rs contains no fileUploads/upload lookup. upload_denied is only !session_present or a non-continuable subagent, and file_intake_available is only session presence plus continuability. Per-session shared/free grants cannot enable intake and per-session denials cannot disable it.
- Oracle refs: `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:63-66`; `packages/client/ui-session/src/client/index.ts:625-638`
- Candidate refs: `rust/apps/dsh-gpui/src/main.rs:18839-18840`; `exact-source-grep.txt`
- Reproduction:
  1. Open a shared/free Session whose Session resource grants or denies fileUploads/upload differently from the global baseline.
  2. Oracle: that Session-scoped answer controls intake. Candidate: intake chrome/behavior ignores the access frame.

### F50-APC-003 — Host attachment refusal reason and non-retryable state are lost, producing the wrong failed-chip UI
- Severity/status/fleet45 overlap: `medium` / `open` / `new`.
- Oracle expectation: session/attachment-invalid and subagent/attachment-invalid preserve details.reason; ComposerAttachments renders a refused image as a non-retry warning with localized reason text, while ordinary failures remain retryable.
- Candidate actual: upload_composer_path reduces every structured upload error to error.message. NativeComposerAttachment stores only a failure string, upload_state always constructs Failed { retryable: true }, and sync_composer_attachment_view explicitly sets projection.refusal=None. Consequently a host-refused image is shown as an ordinary retryable failure without the exact explanation.
- Oracle refs: `packages/client/ui-conversation/src/client/service.ts:423-428`; `packages/client/ui-attachment/src/client/ComposerAttachments.tsx:87-109`
- Candidate refs: `rust/apps/dsh-gpui/src/main.rs:1386-1393`; `rust/apps/dsh-gpui/src/main.rs:1485-1489`; `rust/apps/dsh-gpui/src/main.rs:12980-12996`; `rust/apps/dsh-gpui/src/main.rs:7177-7199`
- Reproduction:
  1. Admit an image the host refuses (for example unsupported dimensions/type).
  2. Oracle: warning chip is non-retryable and exposes the specific refusal. Candidate: generic retryable error chip.

### APC-010 — Refusal explanations remain hover-only and cannot be pinned by click/tap
- Severity/status/fleet45 overlap: `minor` / `open` / `residual`.
- Oracle expectation: The refusal thumbnail is wrapped in Tooltip openOnClick so click/tap pins the explanation.
- Candidate actual: The GPUI refusal branch attaches only the standard hover tooltip and supplies no click-to-pin behavior. F50-APC-003 currently prevents composer host refusals from reaching this branch, but the component implementation remains non-oracle.
- Oracle refs: `packages/client/ui-attachment/src/client/ComposerAttachments.tsx:97-109`
- Candidate refs: `rust/crates/client/ui-attachment/src/units/u146a/view.rs:688-713`; `rust/crates/client/ui-attachment/src/units/u146a/view.rs:1235-1243`
- Reproduction:
  1. Create a refused image chip.
  2. Click/tap the warning rather than hovering.
  3. Oracle: explanation pins open. Candidate: no pinned explanation.

### APC-011 — Preview lightbox focus and Tab trapping do not match the oracle
- Severity/status/fleet45 overlap: `minor` / `open` / `residual`.
- Oracle expectation: The close button is focused when the lightbox opens, Tab is prevented and returned to that close control while modal, Escape/backdrop/close close it, and opener focus is restored.
- Candidate actual: GPUI stores/focuses the preview container focus handle, handles Escape/backdrop/close and restores opener focus, but has no close-control initial focus or Tab trap.
- Oracle refs: `packages/client/ui-primitives/src/ImageLightbox.tsx:40-53`; `packages/client/ui-primitives/src/ImageLightbox.tsx:56-68`
- Candidate refs: `rust/crates/client/ui-attachment/src/units/u146a/view.rs:313-336`; `rust/crates/client/ui-attachment/src/units/u146a/view.rs:1391-1460`
- Reproduction:
  1. Open an image preview from a composer chip.
  2. Inspect initial focus and press Tab.
  3. Oracle: close control starts focused and Tab is trapped there. Candidate: container focus/no equivalent trap.

### F50-APC-004 — Removing a chip does not abort its in-flight upload operation
- Severity/status/fleet45 overlap: `medium` / `open` / `new`.
- Oracle expectation: releaseDraftAttachment deletes the draft, revokes image preview state, aborts the active upload controller, and drops upload state.
- Candidate actual: remove_composer_attachment only removes the row and repaints. upload_composer_path is always invoked with cancellation None and no operation table exists, so the network/file-upload task continues after removal and can still emit late progress/settlement events.
- Oracle refs: `packages/client/ui-conversation/src/client/service.ts:504-523`
- Candidate refs: `rust/apps/dsh-gpui/src/main.rs:13202-13207`; `rust/apps/dsh-gpui/src/main.rs:1461-1483`; `rust/apps/dsh-gpui/src/main.rs:13160-13200`
- Reproduction:
  1. Pick/drop a large file and remove its chip while upload is in flight.
  2. Oracle: upload aborts. Candidate: upload continues to completion invisibly.

### F50-APC-005 — Upload-held submission always says files are still uploading, even for failed/refused uploads
- Severity/status/fleet45 overlap: `medium` / `open` / `new`.
- Oracle expectation: Enter while uploads hold the send explains the first failed draft: ordinary failures use file.uploadFailed, while structured session/subagent attachment refusals use attachmentErrorText with imageLimits and the exact reason. Only uploads still in flight use file.stillUploading.
- Candidate actual: composer_uploads_pending deliberately holds failed non-inline rows, but submit_composer_admission always emits file.stillUploading for every held row. The Rust attachment_error_text helper and file.uploadFailed locale exist, yet no caller in dsh-gpui main uses them for this admission state.
- Oracle refs: `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:100-122`
- Candidate refs: `rust/apps/dsh-gpui/src/main.rs:13258-13265`; `rust/apps/dsh-gpui/src/main.rs:13381-13391`; `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:379-415`
- Reproduction:
  1. Admit a file upload and force it to fail (or receive a host refusal).
  2. Press Enter while the failed chip remains.
  3. Oracle: the transient explanation says upload failed or gives the exact localized refusal. Candidate: it says files are still uploading even though no upload is in flight.

## Fixed/passing fleet45 overlap
- `APC-003` / `fixed` — continuable-subagent inline images: main.rs:13113-13142 computes ordinary_session and marks subagent images inline; intake_rejection rejects generic files for continuable children; noncontinuable children return before intake.
- `APC-004` / `fixed` — upload-state repaint wake: start_host_listener drains composer-attachment events every 50ms inside entity.update and calls cx.notify at main.rs:6463-6482; progress/settled handlers refresh projections at 7157-7199.
- `APC-006` / `fixed/changed` — non-ready upload admission: composer_uploads_pending holds uploading and failed non-inline rows at main.rs:13258-13265; submit returns with file.stillUploading at 13381-13391; prompt parts include only ready attachments at 13267-13287, so the old silent inline fallback is absent.
- `APC-013` / `fixed for ExternalPaths intake` — non-continuable subagent admission: intake_composer_paths rejects a noncontinuable child before batch intake at main.rs:13056-13070.

## Fleet45 overlap classification
- `APC-001`: **residual** — pathful non-image upload instead of reference insertion remains mechanically present in ExternalPaths intake
- `APC-002`: **stale** — the fleet45 always-offered synthetic File row manifestation is obsolete because 2af33fae has no GPUI File row at all; the live intake-gate concern survives in changed form as F50-APC-001/F50-APC-002
- `APC-003`: **fixed** — continuable-subagent images are inline and generic files rejected in the implemented intake path
- `APC-004`: **fixed** — host event listener drains upload events inside entity.update and calls cx.notify
- `APC-005`: **residual** — no upload operation generation/token protects retry callbacks
- `APC-006`: **fixed** — uploading and failed non-inline rows hold admission; silent inline fallback absent
- `APC-007`: **residual** — ordering improved, but on_retire/abandon settlement is absent
- `APC-008`: **residual** — prompt/cancel decisions remain hard-coded false in GPUI facts
- `APC-009`: **stale** — wrong File-row label/icon/section cannot occur because the row itself is missing; superseded by F50-APC-001
- `APC-010`: **residual** — component still lacks click-to-pin refusal tooltip, though host refusal projection is also broken
- `APC-011`: **residual** — lightbox still lacks close-control initial focus and Tab trap
- `APC-012`: **residual** — Session-scoped fileUploads/upload remains absent; in GPUI main there is no upload access lookup at all
- `APC-013`: **fixed** — non-continuable child returns before intake in implemented ExternalPaths path

## Pass/fail matrix
| Area | Oracle | Candidate | Result |
|---|---:|---:|---|
| File picker row contribution and exact Add/icon presentation | pass | fail | F50-APC-001 open; changed APC-002/APC-009 |
| Live file picker/intake availability and machine-busy gate | pass | fail | F50-APC-002 plus APC-012 open |
| Pathful desktop non-image/directory reference insertion | pass | fail | APC-001 residual |
| Continuable-subagent inline image drafts | pass | pass | APC-003 fixed |
| Non-continuable subagent owner admission refusal | pass | pass | APC-013 fixed for implemented ExternalPaths intake |
| Upload progress/ready/error repaint invalidation | pass | pass | APC-004 fixed by host listener drain + cx.notify |
| Retry operation identity/stale callback guard | pass | fail | APC-005 residual |
| Pending echo/admission retirement lifecycle | pass | fail | APC-007 residual/changed |
| Session prompt/cancel exact access chrome | pass | fail | APC-008 residual |
| Session-scoped fileUploads/upload access | pass | fail | APC-012 residual/changed |
| Host refusal exact chip state/retryability/explanation | pass | fail | F50-APC-003 new |
| Refusal click/tap pinned explanation | pass | fail | APC-010 residual |
| Preview close-control initial focus and Tab trap | pass | fail | APC-011 residual |
| Preview Escape/backdrop close and opener focus restore | pass | pass | implemented at u146a/view.rs:326-336,1402-1408 |
| Chip removal immediate UI update | pass | pass | remove_composer_attachment repaints |
| Chip removal aborts upload | pass | fail | F50-APC-004 new |
| Uploading/failed non-ready rows hold submit admission | pass | pass | APC-006 fixed/changed |
| Upload-held submit explains failed/refused upload exactly | pass | fail | F50-APC-005 new |

Overall: **fail**. 12 exact-candidate defects remain open. Runtime interaction evidence is separated from static evidence and does not affect the mechanical source findings.
