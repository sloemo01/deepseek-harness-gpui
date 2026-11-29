# attachment-paste-drop-residual fleet55 central 973e2052
Generated: 2026-11-29T12:26:26.383611Z
Status: **FAIL** (10 defects). Exact fresh binaries were sha256/size-verified against the fleet55 manifest. GUI interaction was not launched because `/tmp/dsh55-runtime-lock` was continuously owned by other fleet55 lanes at each probe; this lane never stole the lock and never launched a stale or unverified process. Static exact-candidate evidence is conclusive for absent/unwired behavior and behavior-preserving residual code.

## Runtime freshness and serialization
- Candidate: `973e20525b92dc7cd03d9f693c4dac30531dc9eb`
- Manifest/binary build time: `2026-11-29T12:16:25.255056+00:00`
- `dsh` sha256/size matched manifest; `dsh-gpui` sha256/size matched manifest (`binary-verification.json`).
- Launch time: none; screenshot time: none. Runtime status: blocked by serialization lock, not by missing/stale binary.
- Lock observation 2026-11-29T12:17:04Z: `bash-jobs-lifecycle-residual pid=40072`
- Lock observation 2026-11-29T12:22:40Z: `prompt-error-cancel-surface pid=42632`
- Lock observation 2026-11-29T12:25:10Z: `plugin-invoke-registry-residual pid=64714`
- Lock observation 2026-11-29T12:27:30Z: `memory-payload-node-attribution pid=37017`

## Candidate freshness / oracle
- Oracle HEAD: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`
- Relevant non-main Rust files are byte-identical to fleet54; all extracted attachment paste/drop/upload/chip/failure/echo sections of `main.rs` are byte-identical to fleet54 (`mechanical-comparison.json`).
- `main.rs` changed for question/model/settings/permission work, but `main_diff_changed_lines_matching_attachment_terms` is zero. The new Ask-question early return at `rust/apps/dsh-gpui/src/main.rs:18680-18684` was reviewed for attachment interaction: oracle chain overlay semantics keep the hidden fallback composer mounted, so the continued external-path wrapper does not by itself establish a new attachment mismatch; the pre-existing unwired/gating defects remain the lane findings.
- Evidence method: exact `git show 973e20525b92dc7cd03d9f693c4dac30531dc9eb:path`, exact candidate `git grep`, mechanical section hashes, plus oracle line reads. No product files edited, no commits, no branch switches.

## Defects
### AP-1 — Composer clipboard paste ignores every attachment payload, including images (critical; fleet45 residual; residual at 973e2052)
Reproduction: Copy image data, a PDF, or a folder. Focus the native composer and press Cmd+V. Expected image/file/folder intake and a chip/reference; actual only plain text is inserted because the composer reads ClipboardItem.text() and never inspects file/image clipboard entries.
Evidence:
- `rust/crates/ui-prelude/src/composer_view.rs:203-206 reads only cx.read_from_clipboard().and_then(|item| item.text())`
- usage-grep.txt: ComposerFileIntake/PasteEvent occur only in ui-conversation definitions/tests/exports, not dsh-gpui production wiring
- oracle packages/client/ui-conversation/src/client/input/editor/keymap.ts:342-358
- oracle packages/client/ui-conversation/src/client/input/file-intake.ts:21-34

### AP-2 — No document-level paste routing to the main/most-recent composer (major; fleet45 residual; residual at 973e2052)
Reproduction: Copy an image, focus the transcript or another non-editable region, then press Cmd+V. Expected routing to the most recently focused accepting composer/main composer; actual no document adapter exists in the GPUI shell, so nothing reaches intake.
Evidence:
- `rust/crates/client/ui-conversation/src/units/u125a/file_intake.rs:56-164 defines the router`
- usage-grep.txt: no dsh-gpui production construction/listener for ComposerFileIntake or PasteEvent
- oracle packages/client/ui-conversation/src/client/input/file-intake.ts:41-99

### AP-3 — Document-wide drop recognition, full overlay, and blocked feedback remain unwired in the native shell (major; fleet45 residual; residual at 973e2052)
Reproduction: Drag a file over the transcript/window chrome without releasing exactly in the composer seat. Expected document-wide accept overlay or blocked overlay/dropEffect none; actual transcript/window drops are ignored and the attachment surface state machine/overlay is never driven by dsh-gpui.
Evidence:
- `rust/apps/dsh-gpui/src/main.rs:19710-19718 and 20245-20253 register only composer-seat ExternalPaths handlers that tint the seat`
- `rust/crates/client/ui-attachment/src/units/u146a/view.rs:230-264 defines drag_enter/drop_items state machine`
- usage-grep.txt: no GPUI production drag_enter/drop_items call sites; browser.rs document listeners are not used by the native dsh-gpui shell
- oracle packages/client/ui-attachment/src/client/drop-events.ts:32-94
- oracle packages/client/ui-attachment/src/client/ComposerAttachments.tsx:45-61

### AP-4 — Desktop path-reference classification is bypassed; directories silently vanish (major; fleet45 residual; residual at 973e2052)
Reproduction: Drop /tmp/report.pdf and /tmp/folder on the composer. Expected host absolute-path file/folder reference chips/mentions where appropriate; actual every regular file is byte-uploaded and directories disappear without chip, mention, or rejection.
Evidence:
- `rust/crates/client/ui-conversation/src/units/u121a/apply.rs:565-630 implements classify_file_intake`
- usage-grep.txt: classify_file_intake occurs only at definition/test, not production GPUI intake
- `rust/apps/dsh-gpui/src/main.rs:13047-13168 production intake uploads regular files and does if path.is_dir() { continue; } at 13132-13135`
- oracle packages/client/ui-conversation/src/client/apply.ts:498-538

### AP-5 — Host-refusal explanation cannot be click/tap pinned (minor; fleet45 residual; residual at 973e2052 (latent behind AP-9))
Reproduction: With a refusal projection present, click/tap the refused image and move the pointer away. Expected explanation pins open as the only explanation; actual hover tooltip disappears. Production refusal population is additionally absent because of AP-9.
Evidence:
- `rust/crates/client/ui-attachment/src/units/u146a/view.rs:703-712 consumes refusal text and 1235-1242 attaches only .tooltip`
- GPUI tooltip behavior is hover-based; no owner click handler or pinned state exists
- oracle packages/client/ui-attachment/src/client/ComposerAttachments.tsx:87-109 uses openOnClick

### AP-6 — Attachment object publication lacks oracle-grade integrity/immutability/durability for image/general object paths (major; fleet45 residual-narrowed; residual at 973e2052)
Reproduction: Corrupt an existing image object then save identical bytes: publish_object returns success from metadata existence without verifying digest. Save into a fresh tree and crash before unrelated syncs: the v1/root/home boundary synchronization is not performed, so newly created parent entries are not proven durable. File-alias dedup has a narrower separate correction path, but image/general object publication remains weak.
Evidence:
- `rust/crates/attachment/attachment-local/src/units/u009b/canonical_store.rs:111-148 publish_object returns success on metadata existence without rehashing, writes non-readonly objects, and does not fsync file contents`
- `canonical_store.rs:184-198 sync_ancestors_below_root stops before syncing the root/home boundary`
- `canonical_store.rs:649,674 image/general saves call publish_object; staged immutable hard-link publication is not used there`
- oracle packages/attachment/attachment-local/src/file-store.ts:93-140
- oracle packages/attachment/attachment-local/src/store.ts:155-227,271-301,349-381

### AP-7 — Pure-horizontal wheel pans over the chip rail are consumed (minor; fleet45 residual; residual at 973e2052)
Reproduction: Use a pure horizontal trackpad pan at either end of an overflowing attachment rail. Expected native propagation; actual the GPUI view scrolls/consumes the gesture because it bypasses the platform-neutral helper.
Evidence:
- `rust/crates/client/ui-attachment/src/units/u146a/view.rs:1284-1312 special-cases delta_y == 0 && delta_x != 0 to Some(delta_x) and stops propagation`
- `rust/crates/client/ui-attachment/src/units/u146a/mod.rs:477-502 correct helper returns None for delta_y == 0`
- oracle packages/client/ui-attachment/src/AttachmentRail.tsx:100-122 returns when event.deltaY === 0

### AP-8 — Composer drop does not honor the can_accept_drop/machine-busy gate (major; fleet50/fleet52 regression versus fleet45; residual at 973e2052)
Reproduction: Submit a prompt so the input machine is adjudicating/submitting/sending, then drag a file onto the composer. Expected refusal before intake; actual uploads start and chips are added because both wrappers and intake are unconditional with respect to input-machine phase/upload denial/file-intake availability.
Evidence:
- `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:124,242-246 computes can_accept_drop including machine_busy`
- `rust/apps/dsh-gpui/src/main.rs:19710-19718 and 20245-20253 unconditionally advertises/accepts ExternalPaths`
- `rust/apps/dsh-gpui/src/main.rs:13047-13168 intake_composer_paths has no input phase/can_accept_drop check`
- oracle packages/client/ui-conversation/src/client/apply.ts:498-503
- oracle packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:247-249,277
- oracle packages/client/ui-attachment/src/client/drop-events.ts:57-80

### AP-9 — Upload failure reasons/host refusals are discarded and failure copy is wrong (major; fleet50/fleet52 regression versus fleet45; residual at 973e2052)
Reproduction: Drop an image the Host refuses (details.reason such as IMAGE_TOO_LARGE or UNSUPPORTED_IMAGE_TYPE), or fail an upload and press Enter. Expected coded nonretryable refusal with localized explanation and file.uploadFailed for ordinary failure; actual typed reason/details are lost, every failure is retryable, refusal is never projected, and Enter copy is always stillUploading.
Evidence:
- `rust/apps/dsh-gpui/src/main.rs:1477-1480 maps typed upload failure to error.message/error.to_string`
- `main.rs:1370-1383 NativeComposerAttachment stores failure: Option<String> and marks every failure retryable`
- `main.rs:7185-7193 settled handling stores only receiptId or a plain error string; main.rs:13001 sets projection.refusal = None`
- `main.rs:13397-13399 uses file.stillUploading for held uploads`
- oracle packages/client/ui-conversation/src/client/service.ts:423-428
- oracle packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:118-122

### AP-10 — Submitted file echo uses the transient receipt id as attachmentId and drops the durable returned file reference (major; fleet50/fleet52 regression versus fleet45; residual at 973e2052)
Reproduction: Drop a text/PDF file, wait for upload ready, and submit. Expected local echo carries the upload receipt durable file object (sha256 attachment id, sanitized name/bytes); actual echo uses receipt_id and local metadata, so it names no valid durable attachment and diverges after Host sanitization.
Evidence:
- `rust/crates/client/file-upload/src/units/u167a/types.rs:165-170 receipt carries receipt_id plus durable file FileAttachmentRef`
- `rust/apps/dsh-gpui/src/main.rs:1358-1370 stores only receipt_id in NativeComposerAttachment; main.rs:7185-7187 reads only receiptId from the receipt payload`
- `main.rs:13426-13431 constructs echo FileAttachmentRef with id=receipt_id and local pre-upload metadata`
- oracle packages/client/ui-conversation/src/client/service.ts:259-275,405-420

## Fleet45 overlap
- `D1_paste_ignored_or_text_only`: residual: image/file clipboard payloads remain unread; text-only paste remains
- `D2_paste_discards_clipboard_files`: residual: generic router exists only as dead library code in native shell
- `D3_no_composer_drop_adapter`: residual: composer-seat drop exists, but document-wide overlay/router remains absent
- `D4_text_only_submission`: fixed-with-caveats: attachment submission exists but echo refs/failure semantics defective (AP-9/AP-10)
- `D5_static_indeterminate_progress`: fixed-with-caveats: progress rendering exists
- `D6_refusal_pinning`: residual
- `D7_file_dedup_storage`: residual-narrowed
- `AP7_rail_wheel_risk`: residual
- `later_wave_defects`: AP-8/AP-9/AP-10 remain residual at 973e2052

## Pass/fail matrix
- `paste.image.focused-composer`: **fail** — image/file payload enters intake and chip appears (AP-1)
- `paste.file.focused-composer`: **fail** — clipboard file enters intake and chip/reference appears (AP-1)
- `paste.document-route`: **fail** — non-editable paste routes to main/most-recent accepting composer (AP-2)
- `drop.document-overlay`: **fail** — document-wide drag recognition and accept/blocked overlay (AP-3)
- `drop.path-classification`: **fail** — host path file/folder references; directories visible or refused (AP-4)
- `chip.refusal-pinning`: **fail** — refusal explanation click/tap pins open (AP-5)
- `dedup.integrity-durability`: **fail** — digest-verified immutable durable object dedup (AP-6)
- `chip.rail-horizontal-wheel`: **fail** — pure horizontal pan remains native at rail edge (AP-7)
- `drop.machine-busy-gate`: **fail** — drop refuses while input machine busy/upload denied (AP-8)
- `failure.typed-reason-copy`: **fail** — typed refusal nonretryable, localized copy, uploadFailed ordinary failure (AP-9)
- `submit.echo-durable-ref`: **fail** — echo carries durable returned FileAttachmentRef not transient receipt id (AP-10)

## Artifact index
- `result.json`
- `defects.json`
- `pass-fail-matrix.json`
- `mechanical-comparison.json`
- `candidate-line-scan.txt`
- `oracle-line-scan.txt`
- `usage-grep.txt`
- `main-diff-fleet54-to-candidate.patch`
- `binary-verification.json`
- `binary-verification.txt`
- `build-manifest-copy.json`
- `runtime-lock-attempt.json`
- `commands.txt`

No screenshots or runtime logs exist for this lane because no product process was launched under the mandatory serialization lock; this is deliberate evidence hygiene rather than use of stale runtime output.
