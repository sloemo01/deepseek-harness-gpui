# attachment-paste-drop-residual fleet57 central 4265dcae
Generated: 2026-11-29T13:51:33.698842Z

Status: **FAIL** (10 residual defects). Exact fresh `dsh-gpui` and `dsh` binaries were sha256/size/mtime-verified against the fleet57 manifest. GUI interaction was not launched because `/tmp/dsh57-runtime-lock` was owned by lane `file-rwe-tools-residual` at the probe and subsequent non-stealing polls; this lane never stole the lock and never launched a stale or unverified process. Static exact-candidate evidence is conclusive for the absent/unwired behavior and behavior-preserving residual code reported here.

## Runtime freshness and serialization

- Candidate: `4265dcaee0524760e053106a80a1dab890e3831f`
- Manifest/binary build time: `2026-11-29T13:44:49.602918+00:00`
- `dsh-gpui` sha256 `7363318b4b0651c3a75243ad614fdfac1519ca85cbd73e592d3a0ef60690a1a0`, size `60595840`, mtime `2026-11-29T13:44:49.500071Z`; all match the manifest (`binary-verification.json`, `build-manifest-copy.json`).
- `dsh` sha256 `09e54515931bff0ff1ce0f12511218d4191d5ef0063a95c0cbfc488d37eae6f5`, size `60634464`; matches the manifest (`binary-shasum.txt`, `binary-stat.txt`).
- Binary verification time: `2026-11-29T13:46:29.988579Z`. Launch time: none; screenshot time: none. Runtime status: blocked by serialization lock, not by missing/stale binary.
- Lock observations: 2026-11-29T13:46:29Z probe and 13:48:18Z/13:50:05Z polls all saw `lane=file-rwe-tools-residual pid=91684 acquired_at=2026-11-29T13:45:42.362089Z` (`runtime-lock-attempt.json`, `runtime-lock-polls.json`).
- No process tree was started, no screenshots exist, and `/tmp/dsh57-attachment-paste-runtime` was removed/never retained.

## Candidate freshness / oracle

- Oracle HEAD: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.
- Exact source method: `git show 4265dcaee0524760e053106a80a1dab890e3831f:path` and exact candidate `git grep`; no mutable parent checkout source was used for conclusions. Oracle excerpts likewise come from `git show HEAD:path` in `/Users/devin/repos/deepseek-harness`.
- `fleet56-to-candidate-file-hashes.json`: all nine lane-bearing Rust files are byte-identical between fleet56 central `71192adb8480ad4c6102f808a241edc620829e61` and exact candidate `4265dcaee0524760e053106a80a1dab890e3831f`. This is a mechanical revalidation chain, not a copied fleet56 conclusion.
- `fleet56-to-candidate-all-files.txt`: the 27 files changed since fleet56 are session title/projection publication, remote connection/pairing, sandbox factories, workspace-path, web/browser chrome, subagent metadata, Node worker, and lockfile files. None is `rust/apps/dsh-gpui/src/main.rs`, `ui-conversation` composer/intake, `ui-attachment`, `attachment-local`, `file-upload` types, or `ui-prelude` composer paste.
- Broad diff scan `fleet56-to-candidate-attachment-term-diff-lines.txt` has only two CSS backdrop-filter lines matched by the substring `drop` in `backdrop`; there are no semantic attachment/paste/upload/receipt/refusal changes.
- `production-wiring-grep.txt` is the negative control: exact candidate `rust/apps/dsh-gpui/src` has no matches for `ComposerFileIntake`, `PasteEvent`, `classify_file_intake`, `drag_enter(`, or `drop_items(`.
- `oracle-mechanical-comparison.json` pairs exact candidate excerpts with oracle behavior expectations; every row is a mismatch. Small exact source excerpts are under `excerpts/` and `oracle-excerpts/` with indexes and hashes.

## Defects

### AP-1 — Composer clipboard paste ignores every attachment payload, including images (critical; fleet45 residual; residual at 4265dcae)
Reproduction: Copy image data, a PDF, or a folder; focus the native composer; press Cmd+V. Expected image/file/folder intake and a chip/reference. Actual only plain text can be inserted because the composer reads ClipboardItem.text() and never inspects file/image clipboard entries.
Evidence:
- rust/crates/ui-prelude/src/composer_view.rs:203-206 reads only cx.read_from_clipboard().and_then(|item| item.text()) (excerpts/candidate-composer-paste.txt)
- production-wiring-grep.txt: ComposerFileIntake/PasteEvent have no matches in rust/apps/dsh-gpui/src
- oracle packages/client/ui-conversation/src/client/input/editor/keymap.ts:342-358 handles PASTE_COMMAND clipboard files before text
- oracle packages/client/ui-conversation/src/client/input/file-intake.ts:21-34 extracts clipboard file items

### AP-2 — No document-level paste routing to the main/most-recent composer (major; fleet45 residual; residual at 4265dcae)
Reproduction: Copy an image, focus the transcript or another non-editable region, then press Cmd+V. Expected routing to the most recently focused accepting composer/main composer; actual no document adapter exists in the GPUI shell, so nothing reaches intake.
Evidence:
- rust/crates/client/ui-conversation/src/units/u125a/file_intake.rs:56-164 defines the router (excerpts/candidate-file-intake-router.txt)
- production-wiring-grep.txt: no dsh-gpui production construction/listener for ComposerFileIntake or PasteEvent
- oracle packages/client/ui-conversation/src/client/input/file-intake.ts:41-99 installs document focusin/paste routing

### AP-3 — Document-wide drop recognition, full overlay, and blocked feedback remain unwired in the native shell (major; fleet45 residual; residual at 4265dcae)
Reproduction: Drag a file over the transcript/window chrome without releasing exactly in the composer seat. Expected document-wide accept overlay or blocked overlay/dropEffect none; actual transcript/window drops are ignored and the attachment surface state machine/overlay is never driven by dsh-gpui.
Evidence:
- rust/apps/dsh-gpui/src/main.rs:19733-19740 and 20292-20299 register only composer-seat ExternalPaths handlers that tint the seat
- rust/crates/client/ui-attachment/src/units/u146a/view.rs:230-264 defines drag_enter/drop_items state machine
- production-wiring-grep.txt: no GPUI production drag_enter/drop_items call sites
- oracle packages/client/ui-attachment/src/client/drop-events.ts:32-94 installs document dragenter/dragover/dragleave/drop listeners
- oracle packages/client/ui-attachment/src/client/ComposerAttachments.tsx:45-61 renders DropOverlay while dragActive

### AP-4 — Desktop path-reference classification is bypassed; directories silently vanish (major; fleet45 residual; residual at 4265dcae)
Reproduction: Drop /tmp/report.pdf and /tmp/folder on the composer. Expected host absolute-path file/folder reference chips/mentions where appropriate; actual every regular file is byte-uploaded and directories disappear without chip, mention, or rejection.
Evidence:
- rust/crates/client/ui-conversation/src/units/u121a/apply.rs:565-630 implements classify_file_intake
- production-wiring-grep.txt: classify_file_intake has no production GPUI intake call site
- rust/apps/dsh-gpui/src/main.rs:13052-13170 production intake uploads regular files and does if path.is_dir() { continue; } at 13138-13140
- oracle packages/client/ui-conversation/src/client/apply.ts:498-538 classifies desktop paths into uploads and file/folder references

### AP-5 — Host-refusal explanation cannot be click/tap pinned (minor; fleet45 residual; residual at 4265dcae (latent behind AP-9))
Reproduction: With a refusal projection present, click/tap the refused image and move the pointer away. Expected explanation pins open as the only explanation; actual hover tooltip disappears. Production refusal population is additionally absent because of AP-9.
Evidence:
- rust/crates/client/ui-attachment/src/units/u146a/view.rs:703-712 consumes refusal text and 1235-1242 attaches only .tooltip
- GPUI tooltip behavior is hover-based; no owner click handler or pinned state exists in the excerpted view
- oracle packages/client/ui-attachment/src/client/ComposerAttachments.tsx:87-109 uses Tooltip openOnClick and explains pinning

### AP-6 — Attachment object publication lacks oracle-grade integrity/immutability/durability for image/general object paths (major; fleet45 residual-narrowed; residual at 4265dcae)
Reproduction: Corrupt an existing image object then save identical bytes: publish_object returns success from metadata existence without verifying digest. Save into a fresh tree and crash before unrelated syncs: the v1/root/home boundary synchronization is not performed, so newly created parent entries are not proven durable. File-alias dedup has a narrower separate correction path, but image/general object publication remains weak.
Evidence:
- rust/crates/attachment/attachment-local/src/units/u009b/canonical_store.rs:111-148 publish_object returns success on metadata existence without rehashing, writes through rename without fsynced immutable hard-link publication, and does not make objects read-only
- canonical_store.rs:184-198 sync_ancestors_below_root stops before syncing the root/home boundary
- canonical_store.rs:649,674 image/general saves call publish_object; staged immutable hard-link publication is not used there
- oracle packages/attachment/attachment-local/src/file-store.ts:93-140 uses publishImmutableObject/publishImmutableAlias
- oracle packages/attachment/attachment-local/src/store.ts:155-227 documents durable-home and immutable-object publication

### AP-7 — Pure-horizontal wheel pans over the chip rail are consumed (minor; fleet45 residual; residual at 4265dcae)
Reproduction: Use a pure horizontal trackpad pan at either end of an overflowing attachment rail. Expected native propagation; actual the GPUI view scrolls/consumes the gesture because it bypasses the platform-neutral helper.
Evidence:
- rust/crates/client/ui-attachment/src/units/u146a/view.rs:1284-1312 special-cases delta_y == 0 && delta_x != 0 to Some(delta_x) and stops propagation
- rust/crates/client/ui-attachment/src/units/u146a/mod.rs:477-502 correct helper returns None for delta_y == 0
- oracle packages/client/ui-attachment/src/AttachmentRail.tsx:100-122 returns when event.deltaY === 0 so pure horizontal pans stay native

### AP-8 — Composer drop does not honor the can_accept_drop/machine-busy gate (major; fleet50/fleet52 regression versus fleet45; residual at 4265dcae)
Reproduction: Submit a prompt so the input machine is adjudicating/submitting/sending, then drag a file onto the composer. Expected refusal before intake; actual uploads start and chips are added because both wrappers and intake are unconditional with respect to input-machine phase/upload denial/file-intake availability.
Evidence:
- rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:124,242-246 computes can_accept_drop including upload denial, file-intake availability, lock, and machine_busy
- rust/apps/dsh-gpui/src/main.rs:19733-19740 and 20292-20299 unconditionally advertises/accepts ExternalPaths
- rust/apps/dsh-gpui/src/main.rs:13052-13170 intake_composer_paths has no input phase/can_accept_drop check
- oracle packages/client/ui-conversation/src/client/apply.ts:498-503 rejects drops while adjudicating/submitting/sending
- oracle packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:247-249,277 computes and enforces canAcceptDrop
- oracle packages/client/ui-attachment/src/client/drop-events.ts:57-80 sets dropEffect none and suppresses onAddFiles when acceptance is false

### AP-9 — Upload failure reasons/host refusals are discarded and failure copy is wrong (major; fleet50/fleet52 regression versus fleet45; residual at 4265dcae)
Reproduction: Drop an image the Host refuses (details.reason such as IMAGE_TOO_LARGE or UNSUPPORTED_IMAGE_TYPE), or fail an upload and press Enter. Expected coded nonretryable refusal with localized explanation and file.uploadFailed for ordinary failure; actual typed reason/details are lost, every failure is retryable, refusal is never projected, and Enter copy is always stillUploading.
Evidence:
- rust/apps/dsh-gpui/src/main.rs:1478-1481 maps typed upload failure to error.message/error.to_string
- main.rs:1360-1383 NativeComposerAttachment stores failure: Option<String> and marks every failure retryable
- main.rs:7188-7196 settled handling stores only receiptId or a plain error string; main.rs:13006 sets projection.refusal = None
- main.rs:13402-13408 uses file.stillUploading for held uploads
- oracle packages/client/ui-conversation/src/client/service.ts:423-428 preserves refusal reason/details
- oracle packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:118-122 selects file.uploadFailed or localized refusal copy

### AP-10 — Submitted file echo uses the transient receipt id as attachmentId and drops the durable returned file reference (major; fleet50/fleet52 regression versus fleet45; residual at 4265dcae)
Reproduction: Drop a text/PDF file, wait for upload ready, and submit. Expected local echo carries the upload receipt durable file object (sha256 attachment id, sanitized name/bytes); actual echo uses receipt_id and local metadata, so it names no valid durable attachment and diverges after Host sanitization.
Evidence:
- rust/crates/client/file-upload/src/units/u167a/types.rs:165-170 receipt carries receipt_id plus durable file FileAttachmentRef
- rust/apps/dsh-gpui/src/main.rs:1360-1371 stores only receipt_id in NativeComposerAttachment; main.rs:7188-7189 reads only receiptId from the receipt payload
- main.rs:13431-13435 constructs echo FileAttachmentRef with id=receipt_id and local pre-upload metadata
- oracle packages/client/ui-conversation/src/client/service.ts:259-275 uses storedFileOf(attachment) for echo and receiptId only for transport

## Pass/fail matrix

| case | expected | status | defect |
|---|---|---|---|
| `paste.image.focused-composer` | image/file payload enters intake and chip appears | **fail** | AP-1 |
| `paste.file.focused-composer` | clipboard file enters intake and chip/reference appears | **fail** | AP-1 |
| `paste.document-route` | non-editable paste routes to main/most-recent accepting composer | **fail** | AP-2 |
| `drop.document-overlay` | document-wide drag recognition and accept/blocked overlay | **fail** | AP-3 |
| `drop.path-classification` | host path file/folder references; directories visible or refused | **fail** | AP-4 |
| `chip.refusal-pinning` | refusal explanation click/tap pins open | **fail** | AP-5 |
| `dedup.integrity-durability` | digest-verified immutable durable object dedup | **fail** | AP-6 |
| `chip.rail-horizontal-wheel` | pure horizontal pan remains native at rail edge | **fail** | AP-7 |
| `drop.machine-busy-gate` | drop refuses while input machine busy/upload denied | **fail** | AP-8 |
| `failure.typed-reason-copy` | typed refusal nonretryable, localized copy, uploadFailed ordinary failure | **fail** | AP-9 |
| `submit.echo-durable-ref` | echo carries durable returned FileAttachmentRef not transient receipt id | **fail** | AP-10 |

## Constraints
- Validation/evidence only: no product source edits, no commits, no pushes, no PRs, no branch switches.
- No binaries, node_modules, payload caches, target dirs, or extraction trees were copied into artifacts. Only screenshots/logs/JSON/small source excerpts/scripts are present; in fact runtime screenshots are absent because the lock was never acquired.

