# attachment-paste-drop-residual fleet54 central 4e9cc501
Generated: 2026-11-29T11:39:12.544338+00:00
Status: **FAIL** (10 defects). Runtime interaction was not launched because `/tmp/dsh54-runtime-lock` remained owned by other lanes (first `memory-payload-node-attribution pid=92867`, then `right-sidebar-start-cards-residual fleet54 pid=24432`); exact fresh binaries were sha256-verified against the manifest. Static exact-candidate evidence is conclusive for absent/unwired behavior.
## Runtime freshness
- Candidate: `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057`
- Manifest built at: `2026-11-29T11:33:17.537254+00:00`
- `dsh` sha256 matched: `694fafc98efc8008d6109e12cfacbee27c808d8d3ca8ed21ce19aa149c188c58`
- `dsh-gpui` sha256 matched: `571c520073f6e8bc1aaa1321e83364e8793bad1cee06ce11ac979b7c0ac911c0`
- Binary build time: `2026-11-29T11:33:17.537254+00:00`; launch/screenshot timestamps: none; runtime blocked by lock. No lock stolen, no product process launched.
## Candidate freshness / oracle
- Oracle HEAD: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`
- Relevant non-main Rust files are byte-identical to fleet53; `main.rs` changed, but `main-diff-fleet53-to-candidate.patch` has no hunks in the attachment upload/intake/echo/drop regions. See candidate-object-equality.json.
- Evidence method: exact `git show 4e9cc5011a648ce53bcf7f3de5bf58f6454b7057:path`, exact candidate `git grep`, plus oracle line reads. No product files edited, no commits, no branch switches.
## Defects
### AP-1 — Composer clipboard paste ignores every attachment payload, including images (critical; fleet45 residual-worsened; residual at 4e9cc501)
Reproduction: Copy image data, a PDF, or a folder. Focus the native composer and press Cmd+V. Expected image/file/folder intake and a chip/reference; actual only plain text is inserted because the composer reads ClipboardItem.text() and never inspects file/image clipboard entries.
Evidence:
- `rust/crates/ui-prelude/src/composer_view.rs:203-206 reads only cx.read_from_clipboard().and_then(|item| item.text())`
- `usage-grep.txt: ComposerFileIntake/PasteEvent occur only in ui-conversation definitions/tests/exports, not dsh-gpui production wiring`
- `oracle packages/client/ui-conversation/src/client/input/editor/keymap.ts:342-358`
- `oracle packages/client/ui-conversation/src/client/input/file-intake.ts:21-34`
### AP-2 — No document-level paste routing to the main/most-recent composer (major; fleet45 residual; residual at 4e9cc501)
Reproduction: Copy an image, focus the transcript or another non-editable region, then press Cmd+V. Expected routing to the most recently focused accepting composer/main composer; actual no document adapter exists in the GPUI shell, so nothing reaches intake.
Evidence:
- `rust/crates/client/ui-conversation/src/units/u125a/file_intake.rs:56-164 defines the router`
- `usage-grep.txt: no dsh-gpui production construction/listener for ComposerFileIntake or PasteEvent`
- `oracle packages/client/ui-conversation/src/client/input/file-intake.ts:41-99`
### AP-3 — Document-wide drop recognition, full overlay, and blocked feedback remain unwired in the native shell (major; fleet45 changed/narrowed; residual at 4e9cc501)
Reproduction: Drag a file over the transcript/window chrome without releasing exactly in the composer seat. Expected document-wide accept overlay or blocked overlay/dropEffect none; actual transcript/window drops are ignored and the attachment surface state machine/overlay is never driven by dsh-gpui.
Evidence:
- `rust/apps/dsh-gpui/src/main.rs:19753-19764 and 20288-20299 register only composer-seat ExternalPaths handlers that tint the seat`
- `rust/crates/client/ui-attachment/src/units/u146a/view.rs:230-264 defines drag_enter/drop_items state machine`
- `usage-grep.txt: no GPUI production drag_enter/drop_items call sites; browser.rs document listeners are not used by the native dsh-gpui shell`
- `oracle packages/client/ui-attachment/src/client/drop-events.ts:32-94`
- `oracle packages/client/ui-attachment/src/client/ComposerAttachments.tsx:45-61`
### AP-4 — Desktop path-reference classification is bypassed; directories silently vanish (major; fleet45 residual; residual at 4e9cc501)
Reproduction: Drop /tmp/report.pdf and /tmp/folder on the composer. Expected host absolute-path file/folder reference chips/mentions where appropriate; actual every regular file is byte-uploaded and directories disappear without chip, mention, or rejection.
Evidence:
- `rust/crates/client/ui-conversation/src/units/u121a/apply.rs:565-630 implements classify_file_intake`
- `usage-grep.txt: classify_file_intake occurs only at definition/test, not production GPUI intake`
- `rust/apps/dsh-gpui/src/main.rs:13181-13217 production intake uploads regular files and does if path.is_dir() { continue; } at 13182-13184`
- `oracle packages/client/ui-conversation/src/client/apply.ts:496-538`
### AP-5 — Host-refusal explanation cannot be click/tap pinned (minor; fleet45 residual; residual at 4e9cc501 (latent behind AP-9))
Reproduction: With a refusal projection present, click/tap the refused image and move the pointer away. Expected explanation pins open as the only explanation; actual hover tooltip disappears. Production refusal population is additionally absent because of AP-9.
Evidence:
- `rust/crates/client/ui-attachment/src/units/u146a/view.rs:703-712 consumes refusal text and 1242 attaches only .tooltip`
- `GPUI tooltip behavior is hover-based; no owner click handler or pinned state exists`
- `oracle packages/client/ui-attachment/src/client/ComposerAttachments.tsx:87-109 uses openOnClick`
### AP-6 — Attachment object publication lacks oracle-grade integrity/immutability/durability for image/general object paths (major; fleet45 residual-narrowed; residual at 4e9cc501)
Reproduction: Corrupt an existing image object then save identical bytes: publish_object returns success from metadata existence without verifying digest. Save into a fresh tree and crash before unrelated syncs: the v1/root/home boundary synchronization is not performed, so newly created parent entries are not proven durable.
Evidence:
- `rust/crates/attachment/attachment-local/src/units/u009b/canonical_store.rs:111-148 publish_object returns success on metadata existence without rehashing, writes non-readonly objects, and does not fsync file contents`
- `canonical_store.rs:184-198 sync_ancestors_below_root stops before syncing the root/home boundary`
- `canonical_store.rs:649,674 image/general saves call publish_object; staged immutable hard-link publication is not used there`
- `oracle packages/attachment/attachment-local/src/file-store.ts:47-85,93-140`
- `oracle packages/attachment/attachment-local/src/store.ts:125-182,203-227,264-301,349-381`
### AP-7 — Pure-horizontal wheel pans over the chip rail are consumed (minor; fleet45 residual; residual at 4e9cc501)
Reproduction: Use a pure horizontal trackpad pan at either end of an overflowing attachment rail. Expected native propagation; actual the GPUI view scrolls/consumes the gesture because it bypasses the platform-neutral helper.
Evidence:
- `rust/crates/client/ui-attachment/src/units/u146a/view.rs:1284-1312 special-cases delta_y == 0 && delta_x != 0 to Some(delta_x) and stops propagation`
- `rust/crates/client/ui-attachment/src/units/u146a/mod.rs:477-502 correct helper returns None for delta_y == 0`
- `oracle packages/client/ui-attachment/src/AttachmentRail.tsx:100-122 returns when event.deltaY === 0`
### AP-8 — Composer drop does not honor the can_accept_drop/machine-busy gate (major; fleet50/fleet52 regression versus fleet45; residual at 4e9cc501)
Reproduction: Submit a prompt so the input machine is adjudicating/submitting/sending, then drag a file onto the composer. Expected refusal before intake; actual uploads start and chips are added because both wrappers and intake are unconditional with respect to input-machine phase/upload denial/file-intake availability.
Evidence:
- `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:124,242-246 computes can_accept_drop including machine_busy`
- `rust/apps/dsh-gpui/src/main.rs:19753-19764 and 20288-20299 unconditionally advertises/accepts ExternalPaths`
- `rust/apps/dsh-gpui/src/main.rs:13096-13221 intake_composer_paths has no input phase/can_accept_drop check`
- `oracle packages/client/ui-conversation/src/client/apply.ts:498-503`
- `oracle packages/client/ui-attachment/src/client/drop-events.ts:57-80`
### AP-9 — Upload failure reasons/host refusals are discarded and failure copy is wrong (major; fleet50/fleet52 regression versus fleet45; residual at 4e9cc501)
Reproduction: Drop an image the Host refuses (details.reason such as IMAGE_TOO_LARGE or UNSUPPORTED_IMAGE_TYPE), or fail an upload and press Enter. Expected coded nonretryable refusal with localized explanation and file.uploadFailed for ordinary failure; actual typed reason/details are lost, every failure is retryable, refusal is never projected, and Enter copy is always stillUploading.
Evidence:
- `rust/apps/dsh-gpui/src/main.rs:1421-1481 maps typed upload failure to error.message/error.to_string`
- `main.rs:1358-1384 NativeComposerAttachment stores failure: Option<String> and marks every failure retryable`
- `main.rs:7230-7254 settled handling stores only receiptId or a plain error string; main.rs:13050 sets projection.refusal = None`
- `main.rs:13446-13452 uses file.stillUploading for held uploads`
- `oracle packages/client/ui-conversation/src/client/service.ts:423-428`
- `oracle packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:118-141`
### AP-10 — Submitted file echo uses the transient receipt id as attachmentId and drops the durable returned file reference (major; fleet50/fleet52 regression versus fleet45; residual at 4e9cc501)
Reproduction: Drop a text/PDF file, wait for upload ready, and submit. Expected local echo carries the upload receipt durable file object (sha256 attachment id, sanitized name/bytes); actual echo uses receipt_id and local metadata, so it names no valid durable attachment and diverges after Host sanitization.
Evidence:
- `rust/crates/client/file-upload/src/units/u167a/types.rs:165-170 receipt carries receipt_id plus durable file FileAttachmentRef`
- `rust/apps/dsh-gpui/src/main.rs:1358-1369 stores only receipt_id in NativeComposerAttachment; main.rs:7241-7245 reads only receiptId from the receipt payload`
- `main.rs:13462-13482 constructs echo FileAttachmentRef with id=receipt_id and local pre-upload metadata`
- `oracle packages/client/ui-conversation/src/client/service.ts:259-275,405-420`
## Fleet45 overlap
- `D1_paste_ignored_or_text_only`: residual-worsened: image/file clipboard payloads remain unread; text-only paste remains
- `D2_paste_discards_clipboard_files`: residual-worsened: generic router exists only as dead library code in native shell
- `D3_no_composer_drop_adapter`: partially-fixed/residual: composer-seat drop exists; document-wide overlay/router absent
- `D4_text_only_submission`: fixed-with-caveats: attachment submission exists but echo refs/failure semantics defective
- `D5_static_indeterminate_progress`: fixed-with-caveats: progress rendering exists
- `D6_refusal_pinning`: residual
- `D7_file_dedup_storage`: residual-narrowed
- `AP7_rail_wheel_risk`: residual
- `later_wave_defects`: AP-8/AP-9/AP-10 remain residual at 4e9cc501
## Artifact index
- `result.json`, `defects.json`, `pass-fail-matrix.json`: machine-readable verdicts
- `candidate-line-scan.txt`, `oracle-line-scan.txt`: exact source evidence with line numbers
- `usage-grep.txt`: exact candidate wiring scan
- `candidate-object-equality.json`, `main-diff-fleet53-to-candidate.patch`: fleet53-to-candidate freshness comparison
- `binary-verification.json`, `build-manifest-copy.json`, `runtime-lock-attempt.json`, `commands.txt`: freshness/serialization evidence
