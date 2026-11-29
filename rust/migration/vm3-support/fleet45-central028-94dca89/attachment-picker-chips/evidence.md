# attachment-picker-chips validation evidence
## Scope and provenance
- Lane: `attachment-picker-chips` (picked files, chips, preview/removal, upload admission, exact UI states).
- Candidate: `94dca89161d346718661593dcac0d0b06be36273` (`devin/vm3-central6eebbc-ui-validation` / central028 integration), commit timestamp `2026-11-28 21:51:08 -0800`.
- TypeScript oracle checkout: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.
- Static candidate evidence used `git show <exact-candidate>:<path>`; the mutable parent checkout HEAD (`57a22bc1c9747bb065bf72aa8a7435697f503641`) was not used as evidence.
- Oracle excerpts with line numbers are in `oracle-excerpts.txt`; exact candidate excerpts are in `rust-*-excerpts.txt`; machine-readable detail is in `defects.json` and `pass-fail-matrix.json`.
- fleet44 artifacts were used only as an overlap index; every defect below was rechecked against exact candidate source. APC-009 is partially fixed (Add grouping landed) but still residual.

## Runtime freshness and serialization
- `/Users/devin/dsh-fleet45-runtime/build-manifest.json` is for the exact candidate and its `built_at` is `2026-11-29T06:01:22.763363+00:00`.
- `dsh` sha256 `e3ab2e75bf9c8fe9a5e3835c134476f0238ec1ceb3d524620738c95bd363f73e`, size 59,586,688, mtime `2026-11-29T06:01:22.555485+00:00` matched manifest.
- `dsh-gpui` sha256 `5311fb821a3df62232ba7e1f7a9a9fd6367cd1ceb189e460af456ce3c76c9c8f`, size 58,362,464, mtime `2026-11-29T06:01:22.634499+00:00` matched manifest.
- Runtime was **not launched**. `/tmp/dsh45-runtime-lock` stayed owned by `memory-base-light` pid 13468 acquired `2026-11-29T06:06:38Z` during checks at approximately 06:06, 06:08:10, 06:09:25, and 06:10:39 UTC; ownership transitioned from memory-base-light to sync-session-multiclient-residual without a free interval observed. The lane never stole the lock, launched a process, or measured a stale binary. See `runtime-status.json`.

## Mechanical comparison summary
The oracle behavior is highly specific: desktop pathful non-images become `@/path` reference insertions, only pathless files/images create upload drafts, picker availability is a live mounted capability, intake in subagents is tightly constrained, all upload state writes invalidate the UI, stale operations are token-guarded, admission refuses non-ready upload rows, echo ownership is registered before serialization, and Session-scoped access controls exact Send/Stop/file-intake chrome. The candidate implements several useful pure helpers and visual pieces but does not integrate those exact behaviors.

## Defect inventory
### APC-001 — Picked pathful non-image files are uploaded as chips instead of inserted as file-reference mentions
- Severity/status/fleet44 overlap: `major` / `open` / `residual`.
- Oracle expectation: On the desktop oracle, a non-image File with an absolute host path becomes an @/path reference insertion; only pathless files and images become upload drafts.
- Candidate actual: The GPUI picker and external-path conversion read every picked file into DraftFile bytes and add_composer_draft_files always creates upload drafts. No host-path/reference branch is reached even though u121a contains the oracle classification helper.
- Oracle refs: `packages/client/ui-conversation/src/client/apply.ts:506-528`; `apps/desktop/tests/preload-app.spec.ts:127-134`.
- Candidate refs: `rust/apps/dsh-gpui/src/main.rs:12057-12100`; `rust/apps/dsh-gpui/src/main.rs:1917-1944`; `rust/apps/dsh-gpui/src/main.rs:12002-12054`; `rust/crates/client/ui-conversation/src/units/u121a/apply.rs:563-630`.
- Reproduction:
  1. Open an ordinary session composer.
  1. Invoke the leading slash File row.
  1. Choose an existing non-image file such as /tmp/notes.pdf.
  1. Oracle expectation: draft gains an @/tmp/notes.pdf file-reference insertion and no upload chip. Candidate behavior: a generic file chip appears and upload starts.

### APC-002 — The synthetic File row is always offered and its action bypasses the live picker-availability gate
- Severity/status/fleet44 overlap: `major` / `open` / `residual`.
- Oracle expectation: The oracle contribution is available only through inputHub.canPickFiles(sessionId), whose mounted binding requires canAcceptDrop and a non-disabled file input; the file input is disabled for every subagent. Dispatch rechecks availability.
- Candidate actual: Rust inserts a synthetic file command at leading position whenever host commands lack one, and selecting it always replaces the span and calls pick_composer_files. The picker checks only upload denial/controller presence, not subagent, locked, machine-busy, or the live canAcceptDrop decision.
- Oracle refs: `packages/client/ui-conversation/src/client/apply.ts:304-310`; `packages/client/ui-commands/src/client/service.ts:238-240,258-260`; `packages/client/ui-conversation/src/client/input/editor/view-binding.ts:109-117`; `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:522-529`.
- Candidate refs: `rust/apps/dsh-gpui/src/main.rs:13048-13060`; `rust/apps/dsh-gpui/src/main.rs:12517-12520`; `rust/apps/dsh-gpui/src/main.rs:12057-12061`.
- Reproduction:
  1. Open a subagent, locked, machine-busy, or otherwise non-accepting composer.
  1. Type / at leading position and choose File.
  1. Oracle expectation: row absent or action unavailable. Candidate behavior: row is synthesized and can invoke the native picker whenever the controller exists and upload is not denied.

### APC-003 — Images in continuable subagent composers are forced through file upload instead of remaining inline image drafts
- Severity/status/fleet44 overlap: `major` / `open` / `residual`.
- Oracle expectation: The oracle permits intake for continuable subagents but passes ordinary=subagent===null into createDrafts, so subagent images travel inline rather than through file uploads.
- Candidate actual: add_composer_draft_files hard-codes controller.create_drafts(&session_id, &files, true), forcing image uploads for every session shape.
- Oracle refs: `packages/client/ui-conversation/src/client/apply.ts:526-529`; `packages/client/ui-conversation/src/client/service.ts:322-342`.
- Candidate refs: `rust/apps/dsh-gpui/src/main.rs:12028-12054`; `rust/crates/client/ui-conversation/src/units/u119a/service.rs:509-544`.
- Reproduction:
  1. Open a continuable subagent composer.
  1. Paste or otherwise admit a valid PNG.
  1. Oracle expectation: inline image draft with no upload row. Candidate behavior: an image upload starts and its state gates submission.

### APC-004 — Upload-state changes do not wake the GPUI composer, so chip progress/ready/error states can remain stale
- Severity/status/fleet44 overlap: `major` / `open` / `residual`.
- Oracle expectation: The oracle store is observable by React; every progress/ready/error write invalidates the chip and input derivation.
- Candidate actual: The Rust upload subscription only sends through a std::mpsc channel. The send cannot call cx.notify; pump_composer_uploads runs only during composer render or submit. A background transition while idle does not schedule a frame.
- Oracle refs: `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:98-104`; `packages/client/ui-attachment/src/client/ComposerAttachments.tsx:69-144`.
- Candidate refs: `rust/apps/dsh-gpui/src/main.rs:11946-11967`; `rust/apps/dsh-gpui/src/main.rs:18790-18808`; `rust/apps/dsh-gpui/src/main.rs:13371-13378`; `rust/crates/client/ui-conversation/src/units/u119a/service.rs:800-912`.
- Reproduction:
  1. Pick a file whose upload remains in flight after the first post-picker frame.
  1. Leave input idle.
  1. Expected: progress then ready/error repaints as upload state changes. Candidate behavior: chip can retain the last rendered snapshot until an unrelated UI invalidation.

### APC-005 — Stale progress callbacks from a superseded upload can overwrite retry state
- Severity/status/fleet44 overlap: `major` / `open` / `residual`.
- Oracle expectation: The oracle progress closure verifies that the operation token in the cancellation table is still current before writing progress.
- Candidate actual: perform_upload captures only the attachment id and shared store in its progress callback. A late callback from an aborted/replaced operation can write Uploading over the replacement state.
- Oracle refs: `packages/client/ui-conversation/src/client/service.ts:382-414`.
- Candidate refs: `rust/crates/client/ui-conversation/src/units/u119a/service.rs:800-839`; `rust/crates/client/ui-conversation/src/units/u119a/service.rs:877-912`.
- Reproduction:
  1. Force an upload error and click retry.
  1. Deliver a late progress event from the first operation after retry starts.
  1. Expected: old progress ignored. Candidate behavior: stale loaded/total overwrites retry state.

### APC-006 — A non-ready image upload silently falls back to inline image content instead of failing admission
- Severity/status/fleet44 overlap: `medium` / `open` / `residual`.
- Oracle expectation: The oracle throws when an upload row exists for an image and is not ready; only an image with no upload row is intentionally inline.
- Candidate actual: composer_prompt_parts uses a ready receipt when present but otherwise encodes the original image inline even if the row is Uploading or Error. The UI gate normally hides this race, but the owner/service boundary is wrong.
- Oracle refs: `packages/client/ui-conversation/src/client/service.ts:251-264,276-283`; `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:99-104`.
- Candidate refs: `rust/apps/dsh-gpui/src/main.rs:2009-2033`; `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:421-437`.
- Reproduction:
  1. Create an image draft whose upload row is Uploading or Error.
  1. Invoke the owner submission path directly or in a race before the UI gate observes the row.
  1. Expected: upload-not-finished admission error. Candidate behavior: original image bytes are encoded inline and admitted.

### APC-007 — Prompt echo/admission ownership does not implement the oracle paint/retire/settlement lifecycle
- Severity/status/fleet44 overlap: `major` / `open` / `residual/changed`.
- Oracle expectation: Oracle sendSession begins local pending submission before serialization, waits one paint, passes onRetire, seeds admitted image previews, and releases ownership through settlement.
- Candidate actual: Rust prepares/encodes prompt content synchronously before begin_text_submission, passes on_retire: None, and merely removes admitted draft ids after admission. There is no next-paint ordering, unobserved-retire handoff, or settleSubmittedAttachments equivalent.
- Oracle refs: `packages/client/ui-conversation/src/client/service.ts:285-319`; `packages/client/ui-conversation/src/client/service.ts:590-617`.
- Candidate refs: `rust/apps/dsh-gpui/src/main.rs:1961-2050`; `rust/apps/dsh-gpui/src/main.rs:1878-1900`; `rust/apps/dsh-gpui/src/main.rs:13357-13495`.
- Reproduction:
  1. Submit a message with a large image/file.
  1. Expected: echo is registered before expensive serialization and attachment ownership follows the pending-submission retirement lifecycle.
  1. Candidate behavior: serialization precedes echo registration and admitted draft chips are merely removed.

### APC-008 — Shared/free prompt and cancel access states are not projected into the input bar
- Severity/status/fleet44 overlap: `major` / `open` / `residual/changed`.
- Oracle expectation: useAccess answers on the bound Session resource control Send/Stop/file intake: session/prompt omission hides Send, session/cancel omission hides Stop, and fileUploads/upload omission disables file intake.
- Candidate actual: InputBarFacts hard-code prompt_denied:false and cancel_denied:false regardless of the remote-access snapshot. Host may reject the action later, but exact chrome omission is absent.
- Oracle refs: `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:60-66`; `packages/client/ui-conversation/README.md:103`.
- Candidate refs: `rust/apps/dsh-gpui/src/main.rs:19042-19045`.
- Reproduction:
  1. Open a shared/free session view whose access frame lacks session/prompt or session/cancel.
  1. Expected: corresponding Send or Stop button disappears. Candidate behavior: denial facts remain false, so button visibility cannot follow the access frame.

### APC-009 — The File row now has Add-section ordering but still lacks the oracle localized label and paperclip icon
- Severity/status/fleet44 overlap: `minor` / `open` / `partially fixed/residual`.
- Oracle expectation: The oracle row uses input.file localized label, IconPaperclipOutlineRegular, and Add-section metadata.
- Candidate actual: The current candidate now includes file in the Add section and ordering, partially fixing fleet44 APC-009, but the localized-label list and glyph match still omit file, so it renders as lowercase file without the paperclip affordance.
- Oracle refs: `packages/client/ui-conversation/src/client/apply.ts:304-310`; `packages/client/ui-conversation/src/client/service.client.spec.ts:407`.
- Candidate refs: `rust/apps/dsh-gpui/src/main.rs:13068-13090`; `rust/apps/dsh-gpui/src/main.rs:13179-13187`.
- Reproduction:
  1. Open a composer and type / at leading position.
  1. Inspect the File row.
  1. Expected: localized File/Add row with paperclip affordance. Candidate behavior: lowercase file row without oracle icon, despite correct Add grouping.

### APC-010 — Refusal explanations remain hover-only and cannot be pinned by click/tap
- Severity/status/fleet44 overlap: `minor` / `open` / `residual`.
- Oracle expectation: The oracle wraps refusal content in a Tooltip with openOnClick so click/tap pins the explanation.
- Candidate actual: Rust AttachmentView attaches a GPUI hover tooltip to a cursor-default frame and supplies no click-to-pin refusal interaction.
- Oracle refs: `packages/client/ui-attachment/src/client/ComposerAttachments.tsx:97-109`.
- Candidate refs: `rust/crates/client/ui-attachment/src/units/u146a/view.rs:684-693`; `rust/crates/client/ui-attachment/src/units/u146a/view.rs:1216-1223`.
- Reproduction:
  1. Create a host-refused image chip.
  1. Click/tap the refusal icon rather than hovering.
  1. Expected: refusal explanation pins open. Candidate behavior: no pinned explanation.

### APC-011 — Preview lightbox keyboard focus does not match the oracle close-control focus/Tab trap
- Severity/status/fleet44 overlap: `minor` / `open` / `residual`.
- Oracle expectation: The oracle focuses the close control on open, keeps Tab focused on that control while modal, closes on Escape/backdrop/close, and restores opener focus.
- Candidate actual: Rust restores opener focus and handles Escape/backdrop/close, but opening focuses the preview container and no Tab trap/focus cycling exists.
- Oracle refs: `packages/client/ui-primitives/src/ImageLightbox.tsx:40-53,56-72`.
- Candidate refs: `rust/crates/client/ui-attachment/src/units/u146a/view.rs:313-336`; `rust/crates/client/ui-attachment/src/units/u146a/view.rs:1366-1445`.
- Reproduction:
  1. Open an image preview from a composer chip.
  1. Press Tab after the lightbox opens and inspect initial focus.
  1. Expected: close control initially focused and trapped. Candidate behavior: container focus and no equivalent Tab trap.

### APC-012 — Upload access is checked on the global resource instead of the bound Session resource
- Severity/status/fleet44 overlap: `major` / `open` / `new`.
- Oracle expectation: InputBar calls the Session-scope useAccess hook; ui-session implements that hook as remoteAccess.source('session', sessionId, action). A shared/free Session grant listing fileUploads/upload therefore enables intake for that Session.
- Candidate actual: refresh_composer_access calls remote_access_state.global("fileUploads/upload"). Per-session shared/free grants cannot enable upload intake; a viewer whose Session grant includes fileUploads/upload is still treated as upload-denied when no global grant exists.
- Oracle refs: `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:65`; `packages/client/ui-session/src/client/index.ts:155-156,630-637`; `packages/experimental/liveshare/src/client/README.md:5`.
- Candidate refs: `rust/apps/dsh-gpui/src/main.rs:11915-11918`; `rust/apps/dsh-gpui/src/main.rs:11920-11935`.
- Reproduction:
  1. Open a shared/free session whose access baseline grants fileUploads/upload on that Session resource but not globally.
  1. Expected: file intake is enabled. Candidate behavior: composer_upload_denied stays true because only the global resource is consulted.

### APC-013 — Non-continuable subagent image intake is not refused at the owner admission boundary
- Severity/status/fleet44 overlap: `major` / `open` / `new`.
- Oracle expectation: Oracle intakeFiles returns without intake whenever subagent!==null && !continuable; only continuable subagents may intake images, and never generic files/directories.
- Candidate actual: PasteFiles and ExternalFiles call add_composer_draft_files directly. That owner method has no non-continuable-subagent early return and no locked/machine-busy gate; intake_rejection is asked only whether the child is continuable, so a non-continuable subagent can still admit pasted images if the editor emits paste.
- Oracle refs: `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:247-250,277`.
- Candidate refs: `rust/apps/dsh-gpui/src/main.rs:4860-4868`; `rust/apps/dsh-gpui/src/main.rs:12002-12054`; `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:334-380`.
- Reproduction:
  1. Open a non-continuable subagent composer.
  1. Paste a valid PNG into the editable composer.
  1. Expected: intake is refused/no chip. Candidate behavior: the owner admission path can create an image draft and chip because it never checks non-continuable subagent state.

## Pass/fail matrix
| Area | Oracle | Candidate exact candidate | Result |
|---|---:|---:|---|
| Pathful desktop picker classification/reference insertion | pass | fail (APC-001, residual) | fail |
| Live File row availability and picker gate | pass | fail (APC-002, residual) | fail |
| Continuable-subagent inline image drafts | pass | fail (APC-003, residual) | fail |
| Upload progress/ready/error repaint invalidation | pass | fail (APC-004, residual) | fail |
| Retry operation identity/stale progress guard | pass | fail (APC-005, residual) | fail |
| Admission failure for non-ready image upload | pass | fail (APC-006, residual) | fail |
| Pending echo/admission ownership lifecycle | pass | fail (APC-007, residual/changed) | fail |
| Session prompt/cancel exact access chrome | pass | fail (APC-008, residual/changed) | fail |
| File row localization/icon/section parity | pass | fail (APC-009, partially fixed/residual) | fail |
| Refusal tooltip click/tap pinning | pass | fail (APC-010, residual) | fail |
| Image preview focus/Tab trap | pass | fail (APC-011, residual) | fail |
| Session-scoped upload access lookup | pass | fail (APC-012, new) | fail |
| Non-continuable subagent intake admission | pass | fail (APC-013, new) | fail |

Overall: **fail**. Thirteen exact candidate defects remain open; ten overlap fleet44 as residual or partially fixed/residual, and two additional integration defects (APC-012/APC-013) were newly identified while revalidating. Runtime interaction evidence is absent because the shared runtime lock remained busy, not because binaries were stale.
