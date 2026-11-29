# attachment-picker-chips validation evidence

## Scope and provenance
- Lane: `attachment-picker-chips` (picked files, chips, preview/removal, upload admission, exact UI states).
- Candidate: `31fa71b4669701467269b310d760e99e69779a77` (`devin/vm3-central6eebbc-ui-validation` / centralec5 integration), commit timestamp `2026-11-28 22:24:36 -0800`, subject `Deduplicate web core agent dependency`.
- TypeScript oracle checkout: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.
- Static candidate evidence used `git show 31fa71b4669701467269b310d760e99e69779a77:<path>`; the mutable parent checkout was not used as evidence.
- Exact candidate excerpts with line numbers are in `candidate-excerpts.txt`; oracle excerpts are in `oracle-excerpts.txt`; machine-readable detail is in `defects.json` and `pass-fail-matrix.json`.
- fleet45 artifacts were used only as an overlap index. Every fleet45 defect was rechecked against this exact candidate; none is fixed.

## Runtime freshness and serialization
- `/Users/devin/dsh-fleet46-runtime/build-manifest.json` names candidate `31fa71b4669701467269b310d760e99e69779a77`, validation head `31fa71b4669701467269b310d760e99e69779a77`, built_at `2026-11-29T06:28:47.371348+00:00`.
- `dsh` sha256 `f1803e31c156f1609ae8795fe2b253b7c21f2eeb7aa4eff26570159df286fa16`, size 60,176,688, mtime `2026-11-29T06:28:47.220819Z` matched the manifest.
- `dsh-gpui` sha256 `d94054d5f1d3d0ea73369d200ea4ad7a505a5bfdfe6d3a1dab4ad517bba1885b`, size 58,968,816, mtime `2026-11-29T06:28:47.279943Z` matched the manifest.
- Runtime interaction was not launched. Explicit non-stealing `os.mkdir` acquisition attempts at `2026-11-29T06:40:03.487153Z` and `2026-11-29T06:41:17.531830Z` failed because `/tmp/dsh46-runtime-lock` was continuously owned by other lanes; the final owner was `right-sidebar-start-cards-residual` pid 51054 acquired `2026-11-29T06:40:32Z`, after earlier owners at about 06:34, 06:36, and 06:38. See `runtime-lock-attempt.json` and `runtime-status.json`. No stale binary was used.

## Mechanical comparison summary
The oracle behavior remains highly specific: desktop pathful non-images become `@/path` reference insertions; only pathless files/images create upload drafts; picker availability is a live mounted capability; continuable-subagent images remain inline; upload-state writes invalidate UI; stale operations are token-guarded; non-ready upload rows fail admission; echo ownership is registered before serialization and retired through settlement; Session-scoped access controls exact Send/Stop/file-intake chrome. The candidate contains useful pure helpers (`u121a::classify_file_intake`, `u125a::AttachmentPickerGate`) but the GPUI shell does not integrate them into the picker/admission paths. The exact candidate therefore keeps all thirteen fleet45 defects open.

## fleet45 overlap disposition
- fixed: none
- residual: APC-001 through APC-013
- stale: none
- new: none counted; the empty-command-catalog File-row absence is recorded as an additional facet of residual APC-002 rather than a separate defect.

## Defect inventory
### APC-001 — Picked pathful non-image files are uploaded as chips instead of inserted as file-reference mentions
- Severity/status/fleet45 overlap: `major` / `open` / `residual`.
- Oracle expectation: On desktop, a non-image File with an absolute host path becomes an @/path reference insertion; only pathless files and images become upload drafts.
- Candidate actual: The native picker and external-path conversion read every picked file into DraftFile bytes; add_composer_draft_files always creates upload drafts. The exact classify_file_intake/reference helper exists in u121a but is not used by the GPUI picker path.
- Oracle refs: `packages/client/ui-conversation/src/client/apply.ts:506-528`; `apps/desktop/tests/preload-app.spec.ts:127-134`.
- Candidate refs: `rust/apps/dsh-gpui/src/main.rs:12253-12295`; `rust/apps/dsh-gpui/src/main.rs:1924-1950`; `rust/apps/dsh-gpui/src/main.rs:12198-12250`; `rust/crates/client/ui-conversation/src/units/u121a/apply.rs:563-630`.
- Reproduction:
  1. Open an ordinary session composer.
  2. Invoke the leading-slash File row.
  3. Choose an existing non-image file such as /tmp/notes.pdf.
  4. Expected: an @/tmp/notes.pdf reference insertion and no upload chip. Actual candidate: a file upload chip/draft.

### APC-002 — The synthetic File row is not governed by the oracle live picker-availability gate
- Severity/status/fleet45 overlap: `major` / `open` / `residual`.
- Oracle expectation: The File command is registered with localized label/icon and available(session)=inputHub.canPickFiles(sessionId); picking invokes the live input hub.
- Candidate actual: Rust inserts a synthetic file command structurally at leading slash and selecting it always replaces the span and calls pick_composer_files. The picker checks only upload denial/controller presence, not subagent shape, locked state, machine-busy phase, or the canAcceptDrop decision. The u125a AttachmentPickerGate model exists but is not integrated. Additionally, because command_menu_overlay is not reached when a non-loading catalog is empty, the synthetic row can also be absent in that edge state.
- Oracle refs: `packages/client/ui-conversation/src/client/apply.ts:302-310`; `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:247-249,277-285`.
- Candidate refs: `rust/apps/dsh-gpui/src/main.rs:13244-13256`; `rust/apps/dsh-gpui/src/main.rs:12707-12716`; `rust/apps/dsh-gpui/src/main.rs:12253-12257`; `rust/apps/dsh-gpui/src/main.rs:19195-19198`; `rust/crates/client/ui-conversation/src/units/u125a/file_intake.rs:29-54`.
- Reproduction:
  1. Open a composer whose intake is locked/machine-busy or a non-continuable subagent.
  2. Type / at leading position and choose File.
  3. Expected: File action unavailable or picker disabled according to the live gate. Actual candidate: selection reaches the native picker path; the only early-out is upload denial/controller absence.

### APC-003 — Images in continuable subagent composers are forced through file upload instead of remaining inline image drafts
- Severity/status/fleet45 overlap: `major` / `open` / `residual`.
- Oracle expectation: The oracle permits intake for continuable subagents but passes ordinary=(subagent===null) into createDrafts, so subagent images travel inline.
- Candidate actual: add_composer_draft_files hard-codes controller.create_drafts(..., true), forcing image uploads for every session shape.
- Oracle refs: `packages/client/ui-conversation/src/client/apply.ts:526-529`; `packages/client/ui-conversation/src/client/service.ts:322-342`.
- Candidate refs: `rust/apps/dsh-gpui/src/main.rs:12238-12250`; `rust/crates/client/ui-conversation/src/units/u119a/service.rs:511-544`.
- Reproduction:
  1. Open a continuable subagent composer.
  2. Paste/admit a valid PNG.
  3. Expected: inline image draft with no upload row. Actual candidate: an image upload starts and gates submission.

### APC-004 — Upload-state changes do not wake the GPUI composer, so chip progress/ready/error states can remain stale
- Severity/status/fleet45 overlap: `major` / `open` / `residual`.
- Oracle expectation: The observable React store invalidates the chip/input derivation for every progress, ready, or error write.
- Candidate actual: The upload subscription only sends unit values through std::mpsc. The sender cannot call cx.notify; pump_composer_uploads runs only during composer render or submit and itself does not notify. A background upload transition while idle does not schedule a frame.
- Oracle refs: `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:98-104`; `packages/client/ui-attachment/src/client/ComposerAttachments.tsx:69-144`.
- Candidate refs: `rust/apps/dsh-gpui/src/main.rs:12137-12163`; `rust/apps/dsh-gpui/src/main.rs:18864-18867`; `rust/apps/dsh-gpui/src/main.rs:13567`; `rust/crates/client/ui-conversation/src/units/u119a/service.rs:800-912`.
- Reproduction:
  1. Pick a file whose upload remains in flight after the first post-picker frame.
  2. Leave the input idle.
  3. Expected: progress then ready/error repaints as state changes. Actual candidate: the chip can retain the last rendered snapshot until an unrelated invalidation.

### APC-005 — Stale progress callbacks from a superseded upload can overwrite retry state
- Severity/status/fleet45 overlap: `major` / `open` / `residual`.
- Oracle expectation: The progress closure verifies that the operation token/controller in the cancellation table is still current before writing progress.
- Candidate actual: perform_upload captures only the attachment id and shared store in the progress closure. A late callback from an aborted/replaced operation can write Uploading over replacement state. Completion is token-guarded, but progress is not.
- Oracle refs: `packages/client/ui-conversation/src/client/service.ts:382-414`.
- Candidate refs: `rust/crates/client/ui-conversation/src/units/u119a/service.rs:800-839`; `rust/crates/client/ui-conversation/src/units/u119a/service.rs:877-912`.
- Reproduction:
  1. Force an upload error and click retry.
  2. Deliver a late progress event from the first operation after retry starts.
  3. Expected: stale progress ignored. Actual candidate: stale loaded/total can overwrite retry state.

### APC-006 — A non-ready image upload silently falls back to inline image content instead of failing admission
- Severity/status/fleet45 overlap: `medium` / `open` / `residual`.
- Oracle expectation: sendSession throws when an upload row exists for an image and is not ready; only an image with no upload row is intentionally inline.
- Candidate actual: composer_prompt_parts uses a ready receipt when present but otherwise encodes the original image inline even if the row is Uploading or Error. The UI gate normally hides the race, but the owner/service admission boundary is wrong.
- Oracle refs: `packages/client/ui-conversation/src/client/service.ts:251-264,276-283`; `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:99-104`.
- Candidate refs: `rust/apps/dsh-gpui/src/main.rs:2016-2040`; `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:421-437`.
- Reproduction:
  1. Create an image draft whose upload row is Uploading or Error.
  2. Invoke the owner submission path directly or race before the UI gate observes the row.
  3. Expected: upload-not-finished admission error. Actual candidate: original image bytes are encoded inline and admitted.

### APC-007 — Prompt echo/admission ownership does not implement the oracle paint/retire/settlement lifecycle
- Severity/status/fleet45 overlap: `major` / `open` / `residual`.
- Oracle expectation: sendSession begins local pending submission before serialization, waits one paint, passes onRetire, seeds admitted image previews, and releases ownership through settlement.
- Candidate actual: Rust prepares/encodes prompt content synchronously before begin_text_submission, passes on_retire: None, and merely removes admitted draft ids after admission. There is no next-paint ordering, unobserved-retire handoff, or settleSubmittedAttachments equivalent.
- Oracle refs: `packages/client/ui-conversation/src/client/service.ts:285-319`; `packages/client/ui-conversation/src/client/service.ts:590-617`.
- Candidate refs: `rust/apps/dsh-gpui/src/main.rs:13567-13611`; `rust/apps/dsh-gpui/src/main.rs:1885-1903`; `rust/apps/dsh-gpui/src/main.rs:13670-13688`.
- Reproduction:
  1. Submit a message with a large image/file.
  2. Expected: echo is registered before expensive serialization and attachment ownership follows pending-submission retirement.
  3. Actual candidate: serialization precedes echo registration and admitted draft chips are merely removed.

### APC-008 — Shared/free prompt and cancel access states are not projected into the input bar
- Severity/status/fleet45 overlap: `major` / `open` / `residual`.
- Oracle expectation: Session-scope useAccess controls exact chrome: missing session/prompt hides Send and missing session/cancel hides Stop.
- Candidate actual: InputBarFacts hard-code prompt_denied:false and cancel_denied:false regardless of the remote-access snapshot. Later host rejection cannot reproduce exact chrome omission.
- Oracle refs: `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:60-66`; `packages/client/ui-session/src/client/index.ts:155-156,628-637`.
- Candidate refs: `rust/apps/dsh-gpui/src/main.rs:19116-19118`; `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:190-197,240-245`.
- Reproduction:
  1. Open a shared/free session whose access frame lacks session/prompt or session/cancel.
  2. Expected: corresponding Send or Stop button disappears. Actual candidate: denial facts remain false, so visibility cannot follow the frame.

### APC-009 — The File row has Add-section ordering but still lacks the oracle localized label and paperclip icon
- Severity/status/fleet45 overlap: `minor` / `open` / `residual`.
- Oracle expectation: The oracle row uses input.file localized label, IconPaperclipOutlineRegular, and Add-section metadata.
- Candidate actual: file is included in Add grouping and ordering, but the localized-label list and glyph match omit file; it renders as lowercase file without the paperclip affordance.
- Oracle refs: `packages/client/ui-conversation/src/client/apply.ts:304-310`.
- Candidate refs: `rust/apps/dsh-gpui/src/main.rs:13264-13290`; `rust/apps/dsh-gpui/src/main.rs:13304-13315`; `rust/apps/dsh-gpui/src/main.rs:13375-13383`.
- Reproduction:
  1. Open a composer and type / at leading position.
  2. Inspect the File row.
  3. Expected: localized File/Add row with paperclip affordance. Actual candidate: lowercase file row without the oracle icon.

### APC-010 — Refusal explanations remain hover-only and cannot be pinned by click/tap
- Severity/status/fleet45 overlap: `minor` / `open` / `residual`.
- Oracle expectation: The refusal content is wrapped in a Tooltip with openOnClick so click/tap pins the explanation.
- Candidate actual: AttachmentView attaches a GPUI hover tooltip to the refused frame and supplies no click-to-pin refusal interaction.
- Oracle refs: `packages/client/ui-attachment/src/client/ComposerAttachments.tsx:87-109`.
- Candidate refs: `rust/crates/client/ui-attachment/src/units/u146a/view.rs:684-693`; `rust/crates/client/ui-attachment/src/units/u146a/view.rs:1216-1223`.
- Reproduction:
  1. Create a host-refused image chip.
  2. Click/tap the refusal icon rather than hovering.
  3. Expected: explanation pins open. Actual candidate: no pinned explanation.

### APC-011 — Preview lightbox keyboard focus does not match the oracle close-control focus/Tab trap
- Severity/status/fleet45 overlap: `minor` / `open` / `residual`.
- Oracle expectation: The oracle focuses the close control on open, keeps Tab focused on that control while modal, closes on Escape/backdrop/close, and restores opener focus.
- Candidate actual: Rust restores opener focus and handles Escape/backdrop/close, but opening focuses the preview container and no Tab trap/focus cycling exists.
- Oracle refs: `packages/client/ui-primitives/src/ImageLightbox.tsx:40-53,56-72`.
- Candidate refs: `rust/crates/client/ui-attachment/src/units/u146a/view.rs:313-336`; `rust/crates/client/ui-attachment/src/units/u146a/view.rs:1366-1445`.
- Reproduction:
  1. Open an image preview from a composer chip.
  2. Press Tab after the lightbox opens and inspect initial focus.
  3. Expected: close control initially focused and trapped. Actual candidate: container focus and no equivalent Tab trap.

### APC-012 — Upload access is checked on the global resource instead of the bound Session resource
- Severity/status/fleet45 overlap: `major` / `open` / `residual`.
- Oracle expectation: InputBar calls Session-scope useAccess; ui-session implements it as remoteAccess.source(session, sessionId, action).
- Candidate actual: refresh_composer_access calls remote_access_state.global("fileUploads/upload"). Per-session shared/free grants cannot enable upload intake when no global grant exists.
- Oracle refs: `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:60-66`; `packages/client/ui-session/src/client/index.ts:155-156,628-637`; `packages/experimental/liveshare/src/client/README.md:5`.
- Candidate refs: `rust/apps/dsh-gpui/src/main.rs:12111-12114`; `rust/apps/dsh-gpui/src/main.rs:12130-12132`.
- Reproduction:
  1. Open a shared/free session whose baseline grants fileUploads/upload on that Session resource but not globally.
  2. Expected: file intake enabled. Actual candidate: composer_upload_denied stays true because only the global resource is consulted.

### APC-013 — Non-continuable subagent image intake is not refused at the owner admission boundary
- Severity/status/fleet45 overlap: `major` / `open` / `residual`.
- Oracle expectation: intakeFiles returns without intake whenever subagent!==null && !continuable; only continuable subagents may intake images, and never generic files/directories.
- Candidate actual: PasteFiles calls add_composer_draft_files directly. The owner method has no non-continuable-subagent early return and no locked/machine-busy gate; intake_rejection receives only whether the child is continuable, so pasted images can be admitted for a non-continuable subagent if the editor emits paste.
- Oracle refs: `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:247-250,277`.
- Candidate refs: `rust/apps/dsh-gpui/src/main.rs:5016-5024`; `rust/apps/dsh-gpui/src/main.rs:12198-12250`; `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:334-380`; `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:659-661`.
- Reproduction:
  1. Open a non-continuable subagent composer.
  2. Paste a valid PNG into the editable composer.
  3. Expected: intake refused/no chip. Actual candidate: owner admission can create an image draft/chip because it never checks non-continuable subagent state.

## Pass/fail matrix

| Area | Oracle | Candidate exact 31fa71b | Result |
|---|---:|---:|---|
| Pathful desktop picker classification/reference insertion | pass | fail (APC-001, residual) | fail |
| Live File row availability and picker gate | pass | fail (APC-002, residual) | fail |
| Continuable-subagent inline image drafts | pass | fail (APC-003, residual) | fail |
| Upload progress/ready/error repaint invalidation | pass | fail (APC-004, residual) | fail |
| Retry operation identity/stale progress guard | pass | fail (APC-005, residual) | fail |
| Admission failure for non-ready image upload | pass | fail (APC-006, residual) | fail |
| Pending echo/admission ownership lifecycle | pass | fail (APC-007, residual) | fail |
| Session prompt/cancel exact access chrome | pass | fail (APC-008, residual) | fail |
| File row localization/icon/section parity | pass | fail (APC-009, residual) | fail |
| Refusal tooltip click/tap pinning | pass | fail (APC-010, residual) | fail |
| Image preview focus/Tab trap | pass | fail (APC-011, residual) | fail |
| Session-scoped upload access lookup | pass | fail (APC-012, residual) | fail |
| Non-continuable subagent intake admission | pass | fail (APC-013, residual) | fail |

Overall: **fail**. Thirteen exact-candidate defects remain open; all thirteen are residual from fleet45. Runtime interaction evidence is absent because the shared runtime lock remained busy, not because binaries were stale.
