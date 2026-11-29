# attachment-paste-drop-residual fleet56 central 71192adb
Generated: 2026-11-29T13:14:03.404345Z
Status: **FAIL** (10 defects). Exact fresh `dsh-gpui` binary was sha256/size/mtime-verified against the fleet56 manifest. GUI interaction was not launched because `/tmp/dsh56-runtime-lock` was already owned by other fleet56 lanes at the probe; this lane never stole the lock and never launched a stale or unverified process. Static exact-candidate evidence is conclusive for the absent/unwired behavior and behavior-preserving residual code reported here.

## Runtime freshness and serialization
- Candidate: `71192adb8480ad4c6102f808a241edc620829e61`
- Manifest/binary build time: `2026-11-29T13:05:31.842708+00:00`
- `dsh-gpui` sha256 `965e85259f389591618204ccfee23d5094fd0c920e309c7a8c6d54995f8f1461`, size `60595824`, mtime `2026-11-29T13:05:31.715468Z`; all match the manifest (`binary-verification.json`).
- `dsh` sha256 `961d514e8566d7b3ce23bbfd620fd6f387cc508b1f831e2dbfd3e5719191c649`, size `60550000`; matches the manifest (`binary-verification.json`, `build-manifest-copy.json`).
- Launch time: none; screenshot time: none. Runtime status: blocked by serialization lock, not by missing/stale binary.
- Lock attempt 2026-11-29T13:09:06Z: `commands-catalog-residual pid=15869`.
- Post-static probe 2026-11-29T13:13:19Z: `memory-payload-node-attribution pid=72718` (`runtime-lock-attempt.json`).
- No process tree was started, no screenshots exist, and no temp runtime payload remains.

## Candidate freshness / oracle
- Oracle HEAD: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.
- Exact source method: `git show 71192adb8480ad4c6102f808a241edc620829e61:path` and exact candidate `git grep`; no mutable parent checkout source was used for conclusions.
- `fleet55-to-candidate-relevant.diff` shows the central delta relevant to this lane. `main.rs` adds Ask/question-reply copy feedback and test/settings adjustments; `input_bar.rs` adds only `.debug_selector(|| "composer-card".into())`.
- `mechanical-comparison.json` proves every behavior-bearing attachment struct, upload error mapping, settled receipt branch, projection/refusal block, path-intake block, upload-start block, and submit echo block in `main.rs` is byte-identical to fleet55. It also lists byte-identical non-main lane files in `file-hash-comparison.json`.
- The question-reply additions do write text to the clipboard for Ask bubbles, but they do not inspect clipboard file/image items or compose attachment intake; they do not alter any defect conclusion.
- A full 32-file fleet55→candidate diff scan found no attachment behavior edit outside these files. Broad term matches were only Rust ownership `drop(...)`, transcript dropped-row accounting, and a Models settings drag-reorder `on:drop`; `session-controller/composer.rs` changed model request-context/catalog accounting, not prompt attachments (`fleet55-to-candidate-attachment-term-diff-lines.txt`).
- No product files edited, no commits, no branch switches.

## Defects

### AP-1 — Composer clipboard paste ignores every attachment payload, including images (critical; fleet45 residual; residual at 71192adb)
Reproduction: copy image data, a PDF, or a folder; focus the native composer; press Cmd+V. Expected image/file/folder intake and a chip/reference. Actual only plain text can be inserted because the composer reads `ClipboardItem.text()` and never inspects file/image clipboard entries.
Evidence:
- `rust/crates/ui-prelude/src/composer_view.rs:203-206` reads only `cx.read_from_clipboard().and_then(|item| item.text())` (`excerpts/candidate-composer-paste.txt`).
- `usage-grep.txt`: `ComposerFileIntake`/`PasteEvent` occur only in ui-conversation definitions/tests/exports, not dsh-gpui production wiring.
- Oracle `packages/client/ui-conversation/src/client/input/editor/keymap.ts:342-358` handles clipboard files before text (`oracle-excerpts/oracle-keymap-paste.txt`).
- Oracle `packages/client/ui-conversation/src/client/input/file-intake.ts:21-34` extracts file items from clipboard payloads.

### AP-2 — No document-level paste routing to the main/most-recent composer (major; fleet45 residual; residual at 71192adb)
Reproduction: copy an image, focus the transcript or another non-editable region, press Cmd+V. Expected routing to the most recently focused accepting composer/main composer. Actual no document adapter exists in the GPUI shell, so nothing reaches intake.
Evidence:
- `rust/crates/client/ui-conversation/src/units/u125a/file_intake.rs:56-164` defines the router (`excerpts/candidate-file-intake-router.txt`).
- `usage-grep.txt`: no dsh-gpui production construction/listener for `ComposerFileIntake` or `PasteEvent`.
- Oracle `packages/client/ui-conversation/src/client/input/file-intake.ts:41-99` installs document `focusin`/`paste` routing.

### AP-3 — Document-wide drop recognition, full overlay, and blocked feedback remain unwired in the native shell (major; fleet45 residual; residual at 71192adb)
Reproduction: drag a file over the transcript/window chrome without releasing exactly in the composer seat. Expected document-wide accept overlay or blocked overlay/`dropEffect none`. Actual transcript/window drops are ignored and the attachment surface state machine/overlay is never driven by dsh-gpui.
Evidence:
- `rust/apps/dsh-gpui/src/main.rs:19733-19740` and `20292-20299` register only composer-seat `ExternalPaths` handlers that tint the seat (`excerpts/candidate-external-paths-primary.txt`, `candidate-external-paths-secondary.txt`).
- `rust/crates/client/ui-attachment/src/units/u146a/view.rs:230-264` defines `drag_enter`/`drop_items` (`excerpts/candidate-drop-state-machine.txt`).
- `usage-grep.txt`: no GPUI production `drag_enter`/`drop_items` call sites.
- Oracle `packages/client/ui-attachment/src/client/drop-events.ts:32-94` installs document dragenter/dragover/dragleave/drop listeners.
- Oracle `packages/client/ui-attachment/src/client/ComposerAttachments.tsx:45-61` renders `DropOverlay` while drag is active.

### AP-4 — Desktop path-reference classification is bypassed; directories silently vanish (major; fleet45 residual; residual at 71192adb)
Reproduction: drop `/tmp/report.pdf` and `/tmp/folder` on the composer. Expected host absolute-path file/folder reference chips/mentions where appropriate. Actual every regular file is byte-uploaded and directories disappear without chip, mention, or rejection.
Evidence:
- `rust/crates/client/ui-conversation/src/units/u121a/apply.rs:565-630` implements `classify_file_intake` (`excerpts/candidate-classify-file-intake.txt`).
- `usage-grep.txt`: `classify_file_intake` occurs only at definition/test, not production GPUI intake.
- `rust/apps/dsh-gpui/src/main.rs:13052-13170` production intake uploads regular files and does `if path.is_dir() { continue; }` at `13138-13140` (`excerpts/candidate-intake-paths.txt`).
- Oracle `packages/client/ui-conversation/src/client/apply.ts:498-538` classifies host paths into uploads and file/folder references.

### AP-5 — Host-refusal explanation cannot be click/tap pinned (minor; fleet45 residual; residual at 71192adb, latent behind AP-9)
Reproduction: with a refusal projection present, click/tap the refused image and move the pointer away. Expected explanation pins open as the only explanation. Actual hover tooltip disappears. Production refusal population is additionally absent because of AP-9.
Evidence:
- `rust/crates/client/ui-attachment/src/units/u146a/view.rs:703-712` consumes refusal text and `1235-1242` attaches only `.tooltip` (`excerpts/candidate-refusal-consume.txt`, `candidate-refusal-tooltip.txt`).
- No owner click handler or pinned state exists in the GPUI projection.
- Oracle `packages/client/ui-attachment/src/client/ComposerAttachments.tsx:87-109` uses `Tooltip ... openOnClick` and documents pinning.

### AP-6 — Attachment object publication lacks oracle-grade integrity/immutability/durability for image/general object paths (major; fleet45 residual-narrowed; residual at 71192adb)
Reproduction: corrupt an existing image object then save identical bytes: `publish_object` returns success from metadata existence without verifying digest. Save into a fresh tree and crash before unrelated syncs: the v1/root/home boundary synchronization is not performed, so newly created parent entries are not proven durable. File-alias dedup has a narrower separate correction path, but image/general object publication remains weak.
Evidence:
- `rust/crates/attachment/attachment-local/src/units/u009b/canonical_store.rs:111-148` returns success when metadata exists, without rehashing; writes through temp+rename without oracle-grade fsynced immutable hard-link publication/read-only mode (`excerpts/canonical-publish-sync.txt`).
- `canonical_store.rs:184-198` `sync_ancestors_below_root` stops before syncing the root/home boundary.
- `canonical_store.rs:649,674` image/general saves call `publish_object` (`excerpts/canonical-image-general-publish.txt`).
- Oracle `packages/attachment/attachment-local/src/file-store.ts:93-140` uses `publishImmutableObject`/`publishImmutableAlias`.
- Oracle `packages/attachment/attachment-local/src/store.ts:155-227` documents durable-home and digest-verified immutable publication.

### AP-7 — Pure-horizontal wheel pans over the chip rail are consumed (minor; fleet45 residual; residual at 71192adb)
Reproduction: use a pure horizontal trackpad pan at either end of an overflowing attachment rail. Expected native propagation. Actual the GPUI view scrolls/consumes the gesture because it bypasses the platform-neutral helper.
Evidence:
- `rust/crates/client/ui-attachment/src/units/u146a/view.rs:1284-1312` special-cases `delta_y == 0 && delta_x != 0` to `Some(delta_x)` and stops propagation (`excerpts/candidate-rail-wheel.txt`).
- `rust/crates/client/ui-attachment/src/units/u146a/mod.rs:477-502` helper returns `None` for `delta_y == 0`.
- Oracle `packages/client/ui-attachment/src/AttachmentRail.tsx:100-122` returns when `event.deltaY === 0`, leaving pure-horizontal pans native.

### AP-8 — Composer drop does not honor the can_accept_drop/machine-busy gate (major; fleet50/fleet52 regression versus fleet45; residual at 71192adb)
Reproduction: submit a prompt so the input machine is adjudicating/submitting/sending, then drag a file onto the composer. Expected refusal before intake. Actual uploads start and chips are added because both wrappers and intake are unconditional with respect to input-machine phase/upload denial/file-intake availability.
Evidence:
- `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:124,242-246` computes `can_accept_drop` including machine busy (`excerpts/candidate-inputbar-can-accept.txt`, `candidate-inputbar-gate.txt`).
- `rust/apps/dsh-gpui/src/main.rs:19733-19740` and `20292-20299` unconditionally advertise/accept `ExternalPaths`.
- `rust/apps/dsh-gpui/src/main.rs:13052-13170` `intake_composer_paths` has no input phase/`can_accept_drop` check.
- Oracle `packages/client/ui-conversation/src/client/apply.ts:498-503` rejects drops while adjudicating/submitting/sending.
- Oracle `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:247-249,277` computes/enforces `canAcceptDrop`.
- Oracle `packages/client/ui-attachment/src/client/drop-events.ts:57-80` sets `dropEffect = none` and suppresses intake when acceptance is false.

### AP-9 — Upload failure reasons/host refusals are discarded and failure copy is wrong (major; fleet50/fleet52 regression versus fleet45; residual at 71192adb)
Reproduction: drop an image the Host refuses (`details.reason` such as `IMAGE_TOO_LARGE` or `UNSUPPORTED_IMAGE_TYPE`), or fail an upload and press Enter. Expected coded nonretryable refusal with localized explanation and `file.uploadFailed` for ordinary failure. Actual typed reason/details are lost, every failure is retryable, refusal is never projected, and Enter copy is always `stillUploading`.
Evidence:
- `rust/apps/dsh-gpui/src/main.rs:1478-1481` maps typed upload failure to `error.message`/`error.to_string` (`excerpts/candidate-upload-error-map.txt`).
- `main.rs:1360-1383` stores `failure: Option<String>` and marks every failure `retryable: true` (`excerpts/candidate-native-attachment-struct.txt`).
- `main.rs:7188-7196` stores only `receiptId` or a plain error string (`excerpts/candidate-settled-upload.txt`); `main.rs:13006` sets `projection.refusal = None` (`excerpts/candidate-sync-projection.txt`).
- `main.rs:13402-13408` uses `file.stillUploading` for held uploads (`excerpts/candidate-submit-echo.txt`).
- Oracle `packages/client/ui-conversation/src/client/service.ts:423-428` preserves refusal reason/details.
- Oracle `packages/client/ui-conversation/src/client/skeleton/InputBar.tsx:118-122` chooses `file.uploadFailed` or localized refusal copy.

### AP-10 — Submitted file echo uses the transient receipt id as attachmentId and drops the durable returned file reference (major; fleet50/fleet52 regression versus fleet45; residual at 71192adb)
Reproduction: drop a text/PDF file, wait for upload ready, and submit. Expected local echo carries the upload receipt durable file object (sha256 attachment id, sanitized name/bytes). Actual echo uses `receipt_id` and local metadata, so it names no valid durable attachment and diverges after Host sanitization.
Evidence:
- `rust/crates/client/file-upload/src/units/u167a/types.rs:165-170` receipt carries `receipt_id` plus durable `file: FileAttachmentRef` (`excerpts/candidate-upload-receipt-type.txt`).
- `rust/apps/dsh-gpui/src/main.rs:1360-1371` stores only `receipt_id`; `main.rs:7188-7189` reads only `receiptId` from the receipt payload.
- `main.rs:13431-13435` constructs echo `FileAttachmentRef` with `id=receipt_id` and local pre-upload metadata (`excerpts/candidate-submit-echo.txt`).
- Oracle `packages/client/ui-conversation/src/client/service.ts:259-275` uses the stored durable file object for echo and receipt id only for transport.

## Fleet45 overlap
- `D1_paste_ignored_or_text_only`: **residual** — image/file clipboard payloads remain unread; text-only paste remains.
- `D2_paste_discards_clipboard_files`: **residual** — generic router exists only as dead library code in native shell.
- `D3_no_composer_drop_adapter`: **residual** — composer-seat drop exists, but document-wide overlay/router remains absent.
- `D4_text_only_submission`: **fixed-with-caveats** — attachment submission exists but echo refs/failure semantics defective (AP-9/AP-10).
- `D5_static_indeterminate_progress`: **fixed-with-caveats** — progress rendering exists.
- `D6_refusal_pinning`: **residual**.
- `D7_file_dedup_storage`: **residual-narrowed**.
- `AP7_rail_wheel_risk`: **residual**.
- Later-wave AP-8/AP-9/AP-10: **residual at 71192adb**.

## Pass/fail matrix
- `paste.image.focused-composer`: **fail** — image/file payload enters intake and chip appears (AP-1).
- `paste.file.focused-composer`: **fail** — clipboard file enters intake and chip/reference appears (AP-1).
- `paste.document-route`: **fail** — non-editable paste routes to main/most-recent accepting composer (AP-2).
- `drop.document-overlay`: **fail** — document-wide drag recognition and accept/blocked overlay (AP-3).
- `drop.path-classification`: **fail** — host path file/folder references; directories visible or refused (AP-4).
- `chip.refusal-pinning`: **fail** — refusal explanation click/tap pins open (AP-5).
- `dedup.integrity-durability`: **fail** — digest-verified immutable durable object dedup (AP-6).
- `chip.rail-horizontal-wheel`: **fail** — pure horizontal pan remains native at rail edge (AP-7).
- `drop.machine-busy-gate`: **fail** — drop refuses while input machine busy/upload denied (AP-8).
- `failure.typed-reason-copy`: **fail** — typed refusal nonretryable, localized copy, uploadFailed ordinary failure (AP-9).
- `submit.echo-durable-ref`: **fail** — echo carries durable returned FileAttachmentRef, not transient receipt id (AP-10).

## Artifact index
- `result.json`, `defects.json`, `pass-fail-matrix.json`
- `mechanical-comparison.json`, `oracle-mechanical-comparison.json`, `file-hash-comparison.json`
- `candidate-line-scan.txt`, `usage-grep.txt`
- `fleet55-to-candidate-relevant.diff`, `main-inputbar-fleet55-to-candidate-zero-context.diff`
- `excerpts/`, `oracle-excerpts/`, `excerpt-index.json`, `oracle-excerpt-index.json`
- `binary-verification.json`, `build-manifest-copy.json`, `runtime-results.json`, `runtime-lock-attempt.json`
- `runtime_paste_probe.py`, `macgui.py`, `find-window.swift`, `seed-settings.json`, `logs/runtime-actions.jsonl`
- `commands.txt`

No screenshots or runtime product logs exist for this lane because no product process was launched under the mandatory serialization lock; this is deliberate evidence hygiene rather than use of stale runtime output.
