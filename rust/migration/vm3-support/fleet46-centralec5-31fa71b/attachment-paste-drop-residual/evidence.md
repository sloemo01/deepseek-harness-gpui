# attachment-paste-drop-residual — fleet46 exact-candidate revalidation
- Candidate: `31fa71b4669701467269b310d760e99e69779a77`
- Fleet45 baseline: `94dca89161d346718661593dcac0d0b06be36273`
- Generated: `2026-11-29T06:41:10.679973Z`
- Oracle HEAD: `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`
- Verdict: **FAIL**, 7 residual defects.
## Runtime freshness and serialization
Manifest candidate is exact and both binaries match sha256/size (`binary-verification.json`); built at `2026-11-29T06:28:47.371348+00:00`. No GUI/CLI process was launched: `/tmp/dsh46-runtime-lock` was occupied (`runtime-lock.json`), and the source evidence below proves absence/non-wiring conclusively. The lock was never stolen. Because this is static-only validation, structured `binary_built_at` is empty even though the verified manifest timestamp is recorded here.
## Mechanical candidate-delta review
`diff-stat.txt` shows no changes in the relevant ui-conversation/ui-attachment/ui-file-drag/attachment-local crates; only `rust/apps/dsh-gpui` files changed in that scoped diff. `fleet45-to-candidate-file-hashes.json` shows byte-identical hashes for the decisive files. `command-plane-diff.txt` was manually inspected: its changes add model-selection projection/title plumbing and do not alter `StoreAttachments`, `save_file_stream`, or `open_attachment_store`. `main-diff.txt` does not alter `composer_draft_files_from_paths`, `InputBarEvent::ExternalFiles` handling, or composer attachment projection semantics. Thus fleet45 conclusions were revalidated mechanically rather than copied.
## Pass/fail matrix
- **PASS** — direct image paste while composer editor owns paste: evidence rust/crates/ui-prelude/src/composer_view.rs:294-315, rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:659-661, rust/apps/dsh-gpui/src/main.rs:5022-5024.
- **FAIL** — generic clipboard file paste (AP-1): evidence gpui-0.2.2/src/platform.rs:1508-1515, gpui-0.2.2/src/platform/mac/platform.rs:1102-1136, usage-grep.txt.
- **FAIL** — clipboard directory paste (AP-1): evidence gpui-0.2.2/src/platform.rs:1508-1515, packages/client/ui-conversation/src/client/input/file-intake.ts:21-34.
- **FAIL** — document paste outside editable controls (AP-2): evidence rust/crates/client/ui-conversation/src/units/u125a/file_intake.rs:175-194, usage-grep.txt.
- **PARTIAL** — card-local external-path drop intake (AP-4): evidence rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:1032-1037, rust/apps/dsh-gpui/src/main.rs:1924-1950.
- **FAIL** — document-wide drop overlay and blocked feedback (AP-3): evidence usage-grep.txt, rust/crates/client/ui-file-drag/src/units/u168a/mod.rs:23-58, rust/crates/client/ui-attachment/src/units/u146a/view.rs:749-814.
- **PASS** — attachment chips/progress/remove/retry basics: evidence rust/apps/dsh-gpui/src/main.rs:18713-18842, rust/apps/dsh-gpui/src/main.rs:12198-12319.
- **FAIL** — host-refusal explanation pinning (AP-5): evidence rust/crates/client/ui-attachment/src/units/u146a/view.rs:684-694, gpui-0.2.2/src/elements/div.rs:536-553.
- **PASS** — attachment-bearing prompt submission: evidence rust/apps/dsh-gpui/src/main.rs:1968-2058.
- **FAIL** — canonical dedup filename aliases/integrity/durability (AP-6): evidence rust/crates/attachment/attachment-local/src/units/u009b/canonical_store.rs:97-164, packages/attachment/attachment-local/src/file-store.ts:93-140.
- **FAIL** — pure-horizontal rail wheel behavior (AP-7): evidence rust/crates/client/ui-attachment/src/units/u146a/view.rs:1279-1290, packages/client/ui-attachment/src/AttachmentRail.tsx:109-115.

## Defects
### AP-1 — Clipboard file/directory paste is unsupported (major; residual)
Expected: Oracle clipboardFiles accepts every DataTransfer file item and the composer paste command sends generic files plus directory identity into intake (file-intake.ts:21-34; keymap.ts:342-358).

Actual: GPUI ClipboardEntry is only String/Image, the macOS pasteboard reader returns only string/supported image or None, and the composer paste path filters only ClipboardEntry::Image into PasteImages. The only PasteFiles producer is paste_image_files; no production path emits generic clipboard files or directories.

Reproduction: Copy a PDF or folder in Finder, focus the composer, press Cmd+V. Expected a file/folder intake chip or reference. Actual no attachment chip; only text and supported image clipboard representations can be read, and only images are converted to PasteFiles.

Rust evidence: rust/crates/ui-prelude/src/composer_view.rs:294-315, rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:659-661, rust/Cargo.toml:452-455, gpui-0.2.2/src/platform.rs:1502-1515, gpui-0.2.2/src/platform/mac/platform.rs:1102-1136.

Oracle evidence: packages/client/ui-conversation/src/client/input/file-intake.ts:21-34, packages/client/ui-conversation/src/client/input/editor/keymap.ts:342-358.

### AP-2 — No document-level paste routing to the main/most-recent composer (major; residual)
Expected: Oracle createComposerFileIntake registers composers, installs document focusin/paste listeners, chooses the most recently focused accepting composer and otherwise the main composer, and prevents the paste before adding files (file-intake.ts:41-99).

Actual: The Rust u125a router exists as a policy module, but exact-candidate grep finds register_file_intake only as a slot type and PasteEvent/ComposerFileIntake construction/use only inside that module/tests. The GPUI shell never constructs or wires the document router.

Reproduction: Focus the transcript or another non-editable region, copy an image/file, press Cmd+V. Expected the main or most-recent composer to receive the attachment. Actual nothing is routed because no document paste listener exists.

Rust evidence: rust/crates/client/ui-conversation/src/units/u125a/file_intake.rs:1-5, rust/crates/client/ui-conversation/src/units/u125a/file_intake.rs:175-194, rust/crates/client/ui-conversation/src/units/u119a/slots.rs:910-944, usage-grep.txt.

Oracle evidence: packages/client/ui-conversation/src/client/input/file-intake.ts:41-99.

### AP-3 — Document-wide drop recognition, full overlay, blocked feedback, and document-level drop remain unwired (major; residual)
Expected: Oracle installDocumentDropEvents listens on document dragenter/dragover/dragleave/drop, recognizes file drags anywhere, sets copy/none, tracks nested drag depth, renders a full-window enabled/blocked overlay, and forwards document drops with directory facts (drop-events.ts:32-94; ComposerAttachments.tsx:45-61).

Actual: Rust has Surface/AttachmentView overlay logic and a separate ui-file-drag overlay renderer, but exact-candidate grep finds no production caller of AttachmentView::drag_enter/drop_items or render_file_drag_overlay. The only production ExternalPaths drop target is the composer card itself at input_bar.rs:1032-1037. Consequently dragging over the transcript/window produces no immediate full overlay or blocked feedback, and releasing outside the card is ignored.

Reproduction: Drag a file over the transcript/window without releasing exactly on the composer card. Expected immediate full-window accept/blocked overlay and document-level drop. Actual no overlay/state is driven and dropping outside the card is ignored.

Rust evidence: rust/crates/client/ui-attachment/src/units/u146a/mod.rs:184-245, rust/crates/client/ui-attachment/src/units/u146a/view.rs:230-264, rust/crates/client/ui-attachment/src/units/u146a/view.rs:749-814, rust/crates/client/ui-attachment/src/units/u146a/view.rs:1348-1365, rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs:1032-1037, rust/crates/client/ui-file-drag/src/units/u168a/mod.rs:23-58, usage-grep.txt.

Oracle evidence: packages/client/ui-attachment/src/client/drop-events.ts:32-94, packages/client/ui-attachment/src/client/ComposerAttachments.tsx:45-61.

### AP-4 — Desktop path-reference classification is bypassed; directories silently vanish (major; residual)
Expected: On desktop, oracle addFiles uses hostPathBridge.pathFor(file). Non-image files and directories with host paths become absolute-path reference chips; only empty-path files and non-directory images are byte uploads (apply.ts:498-538).

Actual: classify_file_intake implements this policy but is referenced only by its own test. Production drop handling converts each ExternalPaths path with composer_draft_files_from_paths: it filters to path.is_file(), reads bytes, and constructs DraftFile, so PDFs/text/etc are byte-uploaded and directories are silently filtered out before intake.

Reproduction: Drop /tmp/report.pdf and /tmp/folder onto the composer card. Expected absolute-path file/folder reference chips. Actual the PDF is byte-uploaded and the folder silently disappears.

Rust evidence: rust/crates/client/ui-conversation/src/units/u121a/apply.rs:563-630, rust/apps/dsh-gpui/src/main.rs:1924-1950, rust/apps/dsh-gpui/src/main.rs:5016-5024, usage-grep.txt.

Oracle evidence: packages/client/ui-conversation/src/client/apply.ts:498-538.

### AP-5 — Host-refusal explanation cannot be click/tap pinned (major; residual)
Expected: Oracle wraps a refused image thumbnail in Tooltip openOnClick so tapping/clicking pins the explanation (ComposerAttachments.tsx:87-109).

Actual: The Rust composer marks refusal text on the item, but the refused frame only receives interactive(...).cursor_default() with no click handler. interactive uses gpui .tooltip, whose API is hover-based; GPUI tooltip visibility is hidden/scheduled-hide when not hovered. There is no persistent click/tap pin.

Reproduction: After a Host image refusal, click/tap the failed image and move the pointer away. Expected the refusal explanation to persist. Actual only transient hover tooltip behavior exists.

Rust evidence: rust/apps/dsh-gpui/src/main.rs:18758-18768, rust/crates/client/ui-attachment/src/units/u146a/view.rs:684-694, rust/crates/client/ui-attachment/src/units/u146a/view.rs:1216-1224, gpui-0.2.2/src/elements/div.rs:536-553, gpui-0.2.2/src/elements/div.rs:2817-2828.

Oracle evidence: packages/client/ui-attachment/src/client/ComposerAttachments.tsx:87-109.

### AP-6 — Canonical file dedup/layout lacks filename aliases, existing-object integrity validation, portability sanitization, and durable/read-only publication (major; residual)
Expected: Oracle fileLeafName strips both separator styles, control characters, Windows-invalid characters/device names/trailing dot-space; file objects live under file-objects and each digest gets filename-bearing hard-link aliases under files/<shard>/<digest>/<name>; existing objects are rehashed on dedup; publication fsyncs directories and chmods objects read-only (file-store.ts:47-85,93-140; store.ts:349-378).

Actual: Rust publish_object stores a single objects/<shard>/<digest> object and returns early when metadata exists, without rehashing it. save_file/save_file_stream return only that digest path through file_host_path and create no filename alias. display_name strips separators/control chars but does not implement Windows portability sanitization. Writes use write+rename with no read-only chmod or directory fsync durability boundary.

Reproduction: Save identical bytes under two names. Expected one digest object plus filename-bearing aliases; actual only the digest object/path. Corrupt an existing object and save the same bytes; expected ATTACHMENT_CORRUPT, actual existing path is accepted without rehash. Windows-invalid/reserved names are not sanitized to the oracle portable form.

Rust evidence: rust/crates/attachment/attachment-local/src/units/u009b/canonical_store.rs:97-164, rust/crates/attachment/attachment-local/src/units/u009b/canonical_store.rs:388-530, rust/apps/web/src/command_plane.rs:453-480, rust/apps/web/src/command_plane.rs:834-842, rust/crates/boot/app-boot/src/units/u093a/factories.rs:310-317.

Oracle evidence: packages/attachment/attachment-local/src/file-store.ts:47-85, packages/attachment/attachment-local/src/file-store.ts:93-140, packages/attachment/attachment-local/src/store.ts:349-378.

### AP-7 — Pure-horizontal wheel pans over the chip rail are consumed rather than left native (minor; residual)
Expected: Oracle wheel listener returns immediately when deltaY === 0, so a purely horizontal pan remains native (AttachmentRail.tsx:100-122).

Actual: The pure rail_wheel_step helper correctly documents/implements None for deltaY == 0, but the caller bypasses it: if delta_y == 0 && delta_x != 0 it uses Some(delta_x), scrolls the rail, stops propagation, and notifies.

Reproduction: Use a pure horizontal trackpad pan at the end of an overflowing attachment rail. Expected native scrolling/chaining. Actual the rail consumes the gesture.

Rust evidence: rust/crates/client/ui-attachment/src/units/u146a/mod.rs:477-501, rust/crates/client/ui-attachment/src/units/u146a/view.rs:1265-1293.

Oracle evidence: packages/client/ui-attachment/src/AttachmentRail.tsx:100-122.

## Artifact guide
- `binary-verification.json`
- `command-plane-diff.txt`
- `commands.txt`
- `diff-stat.txt`
- `fleet45-to-candidate-file-hashes.json`
- `gpui-dependency-excerpts.txt`
- `main-diff.txt`
- `oracle-excerpts.txt`
- `pass-fail-matrix.json`
- `result.json`
- `runtime-lock.json`
- `rust-excerpts.txt`
- `usage-grep.txt`
