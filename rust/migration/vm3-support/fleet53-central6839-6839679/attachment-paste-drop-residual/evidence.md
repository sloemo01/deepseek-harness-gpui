# attachment-paste-drop-residual fleet53 central 6839679
Generated: 2026-11-29T11:02:07.133749+00:00
Status: **FAIL** (10 defects). Runtime interaction was not launched because `/tmp/dsh53-runtime-lock` remained owned by other lanes (first `bash-jobs-lifecycle-residual pid=85948`, then `memory-payload-node-attribution pid=4442`); exact fresh binaries were sha256-verified against the manifest. Static exact-candidate evidence is conclusive for absent/unwired behavior.
## Runtime freshness
- Candidate: `6839679c8d6163bd9a392e397c242a1b385b661f`
- Manifest built at: `2026-11-29T10:56:56.692688+00:00`
- `dsh` sha256 matched: `b06e368e04e2e64e4351f9ea6e896b88f313a2f6879094b38110c1dd4d0565f0`
- `dsh-gpui` sha256 matched: `c3c075d364cab869c00136c19ef4ed458cbb342a5497bd5d2f155cbcc23c8bed`
- Launch/screenshot timestamps: none; runtime blocked by lock. No lock stolen, no product process launched.
## Candidate freshness / oracle
- Oracle HEAD: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`
- Relevant source diff from fleet52 c9ff5b75 to candidate: empty; see candidate-object-equality.json.
- Evidence method: exact `git show 6839679c8d6163bd9a392e397c242a1b385b661f:path`, exact candidate `git grep`, plus oracle line reads. No product files edited.
## Defects
### AP-1 — Composer clipboard paste ignores every attachment payload, including images (critical; fleet45 residual-worsened; residual at 6839679)
Reproduction: Copy image data, a PDF, or a folder. Focus the composer and press Cmd+V. Expected image/file/folder intake and a chip/reference; actual only plain text is inserted because the Rust composer reads ClipboardItem.text() and never inspects file/image clipboard entries.
Evidence:
- `rust/crates/ui-prelude/src/composer_view.rs:203-206 reads only cx.read_from_clipboard().and_then(|item| item.text())`
- usage-grep.txt: no production PasteEvent/ComposerFileIntake wiring in dsh-gpui
- `oracle packages/client/ui-conversation/src/client/input/editor/keymap.ts:342-358`
- `oracle packages/client/ui-conversation/src/client/input/file-intake.ts:21-34`
### AP-2 — No document-level paste routing to the main/most-recent composer (major; fleet45 residual; residual at 6839679)
Reproduction: Copy an image, focus the transcript or another non-editable region, then press Cmd+V. Expected routing to the most recently focused accepting composer/main composer; actual no document adapter exists, so nothing reaches intake.
Evidence:
- `rust/crates/client/ui-conversation/src/units/u125a/file_intake.rs:56-164 defines the router`
- usage-grep.txt: ComposerFileIntake/PasteEvent occurrences are definitions/tests/exports only; no dsh-gpui production construction/listener
- `oracle packages/client/ui-conversation/src/client/input/file-intake.ts:41-99`
### AP-3 — Document-wide drop recognition, full overlay, and blocked feedback remain unwired (major; fleet45 changed/narrowed; residual at 6839679)
Reproduction: Drag a file over the transcript/window chrome without releasing exactly in the composer seat. Expected document-wide accept overlay or blocked overlay/dropEffect none; actual transcript/window drops are ignored and the attachment surface state machine/overlay is never driven.
Evidence:
- `rust/apps/dsh-gpui/src/main.rs:19754-19760 and 20289-20295 register only composer-seat ExternalPaths handlers that tint the seat`
- `rust/crates/client/ui-attachment/src/units/u146a/view.rs:230-264 defines drag_enter/drop_items state machine`
- usage-grep.txt: no GPUI production drag_enter/drop_items call sites
- `oracle packages/client/ui-attachment/src/client/drop-events.ts:32-94`
- `oracle packages/client/ui-attachment/src/client/ComposerAttachments.tsx:45-61`
### AP-4 — Desktop path-reference classification is bypassed; directories silently vanish (major; fleet45 residual; residual at 6839679)
Reproduction: Drop /tmp/report.pdf and /tmp/folder on the composer. Expected host absolute-path file/folder reference chips where appropriate; actual every regular file is byte-uploaded and directories disappear without chip or rejection.
Evidence:
- `rust/crates/client/ui-conversation/src/units/u121a/apply.rs:565-630 implements classify_file_intake`
- usage-grep.txt: classify_file_intake occurs only at definition/test, not production GPUI intake
- `rust/apps/dsh-gpui/src/main.rs:13213-13320 production intake uploads regular files and does if path.is_dir() { continue; } at 13299-13300`
- `oracle packages/client/ui-conversation/src/client/apply.ts:496-538`
### AP-5 — Host-refusal explanation cannot be click/tap pinned (minor; fleet45 residual; residual at 6839679 (latent behind AP-9))
Reproduction: With a refusal projection present, click/tap the refused image and move pointer away. Expected explanation pins open as the only explanation; actual hover tooltip disappears. Production refusal population is additionally absent because of AP-9.
Evidence:
- `rust/crates/client/ui-attachment/src/units/u146a/view.rs:703-712 consumes refusal text and 1240-1243 attaches only .tooltip`
- `GPUI tooltip behavior is hover-based; no owner click handler or pinned state exists`
- `oracle packages/client/ui-attachment/src/client/ComposerAttachments.tsx:87-109 uses openOnClick`
### AP-6 — Attachment object publication lacks oracle-grade integrity/immutability/durability for image/general object paths (major; fleet45 residual-narrowed; residual at 6839679)
Reproduction: Corrupt an existing image object then save identical bytes: publish_object returns success from metadata existence without verifying digest. Save into a fresh tree and crash before unrelated syncs: the v1/root/home boundary synchronization is not performed, so newly created parent entries are not proven durable.
Evidence:
- `rust/crates/attachment/attachment-local/src/units/u009b/canonical_store.rs:111-148 publish_object returns success on metadata existence without rehashing, writes non-readonly objects, and does not fsync file contents`
- `canonical_store.rs:184-198 sync_ancestors_below_root stops before syncing the root/home boundary`
- `canonical_store.rs:649,674 image saves call publish_object; staged immutable hard-link publication at 316-373 is not used there`
- `oracle packages/attachment/attachment-local/src/file-store.ts:47-85,93-140`
- `oracle packages/attachment/attachment-local/src/store.ts:125-182,203-227,264-301,349-381`
### AP-7 — Pure-horizontal wheel pans over the chip rail are consumed (minor; fleet45 residual; residual at 6839679)
Reproduction: Use a pure horizontal trackpad pan at either end of an overflowing attachment rail. Expected native propagation; actual the GPUI view scrolls/consumes the gesture because it bypasses the platform-neutral helper.
Evidence:
- `rust/crates/client/ui-attachment/src/units/u146a/view.rs:1284-1312 special-cases delta_y == 0 && delta_x != 0 to Some(delta_x)`
- `rust/crates/client/ui-attachment/src/units/u146a/mod.rs:477-502 correct helper returns None for delta_y == 0`
- `oracle packages/client/ui-attachment/src/AttachmentRail.tsx:100-122 returns when event.deltaY === 0`
### AP-8 — Composer drop does not honor the can_accept_drop/machine-busy gate (major; fleet50/fleet52 regression versus fleet45; residual at 6839679)
Reproduction: Submit a prompt so the input machine is adjudicating/submitting/sending, then drag a file onto the composer. Expected refusal before intake; actual uploads start and chips are added because both wrappers and intake are unconditional.
Evidence:
- `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:124,242 computes can_accept_drop`
- `rust/apps/dsh-gpui/src/main.rs:19754-19760 and 20289-20295 unconditionally advertises/accepts ExternalPaths`
- `rust/apps/dsh-gpui/src/main.rs:13213-13296 intake_composer_paths has no input phase/can_accept_drop check`
- `oracle packages/client/ui-conversation/src/client/apply.ts:498-503`
- `oracle packages/client/ui-attachment/src/client/drop-events.ts:57-80`
### AP-9 — Upload failure reasons/host refusals are discarded and failure copy is wrong (major; fleet50/fleet52 regression versus fleet45; residual at 6839679)
Reproduction: Drop an image the Host refuses (details.reason such as IMAGE_TOO_LARGE or UNSUPPORTED_IMAGE_TYPE), or fail an upload and press Enter. Expected coded nonretryable refusal with localized explanation and file.uploadFailed for ordinary failure; actual typed reason/details are lost, every failure is retryable, refusal is never projected, and Enter copy is always stillUploading.
Evidence:
- `rust/apps/dsh-gpui/src/main.rs:1509-1567 maps typed upload failure to error.message/error.to_string`
- `main.rs:1453-1469 NativeComposerAttachment stores failure: Option<String> and marks every failure retryable`
- `main.rs:13156-13167 sets projection.refusal = None`
- `main.rs:13563-13568 uses file.stillUploading for held uploads`
- `oracle packages/client/ui-conversation/src/client/service.ts:423-428`
- `oracle packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:118-141`
### AP-10 — Submitted file echo uses the transient receipt id as attachmentId and drops the durable returned file reference (major; fleet50/fleet52 regression versus fleet45; residual at 6839679)
Reproduction: Drop a text/PDF file, wait for upload ready, and submit. Expected local echo carries the upload receipt durable file object (sha256 attachment id, sanitized name/bytes); actual echo uses receipt_id and local metadata, so it names no valid durable attachment and diverges after Host sanitization.
Evidence:
- `rust/crates/client/file-upload/src/units/u167a/types.rs:169-170 receipt carries receipt_id plus durable file FileAttachmentRef`
- `rust/apps/dsh-gpui/src/main.rs:7357-7358 stores only receiptId in NativeComposerAttachment`
- `main.rs:13592-13597 constructs echo FileAttachmentRef with id=receipt_id and local pre-upload metadata`
- `oracle packages/client/ui-conversation/src/client/service.ts:259-275,405-420`
## Pass/fail matrix
| Surface | Result | Classification |
|---|---|---|
| Composer clipboard paste ignores every attachment payload, including images | fail | fleet45 residual-worsened; residual at 6839679 |
| No document-level paste routing to the main/most-recent composer | fail | fleet45 residual; residual at 6839679 |
| Document-wide drop recognition, full overlay, and blocked feedback remain unwired | fail | fleet45 changed/narrowed; residual at 6839679 |
| Desktop path-reference classification is bypassed; directories silently vanish | fail | fleet45 residual; residual at 6839679 |
| Host-refusal explanation cannot be click/tap pinned | fail | fleet45 residual; residual at 6839679 (latent behind AP-9) |
| Attachment object publication lacks oracle-grade integrity/immutability/durability for image/general object paths | fail | fleet45 residual-narrowed; residual at 6839679 |
| Pure-horizontal wheel pans over the chip rail are consumed | fail | fleet45 residual; residual at 6839679 |
| Composer drop does not honor the can_accept_drop/machine-busy gate | fail | fleet50/fleet52 regression versus fleet45; residual at 6839679 |
| Upload failure reasons/host refusals are discarded and failure copy is wrong | fail | fleet50/fleet52 regression versus fleet45; residual at 6839679 |
| Submitted file echo uses the transient receipt id as attachmentId and drops the durable returned file reference | fail | fleet50/fleet52 regression versus fleet45; residual at 6839679 |

See result.json, pass-fail-matrix.json, usage-grep.txt, candidate-line-scan.txt, candidate-object-equality.json, oracle-line-scan.txt, binary-verification.json, commands.txt.
