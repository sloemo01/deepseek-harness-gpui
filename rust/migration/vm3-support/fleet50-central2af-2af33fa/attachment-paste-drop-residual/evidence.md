# fleet50 lane attachment-paste-drop-residual

- Exact candidate: `2af33fae601a4cfcadca2582fa313f4737286564` (commit timestamp `2026-11-29 00:37:51 -0800`).
- Rust evidence method: `git show 2af33fae601a4cfcadca2582fa313f4737286564:<path>` only. The mutable parent checkout was not used as product evidence; no branch switch, worktree, edit, build, test suite, dependency install, commit, push, or PR.
- TypeScript oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.
- Verdict: **FAIL, 10 defects**.
- Evidence generated: 2026-11-29T08:47-08:54Z.

## Runtime freshness / serialization

`/Users/devin/dsh-fleet50-runtime/build-manifest.json` was absent at 08:42:41Z, 08:45:44Z, and 08:49:19Z, then appeared by 08:53:48Z (`manifest-poll.jsonl`). Both binaries exactly matched the manifest at 08:54:04Z (`binary-verification.json`): `dsh` sha256 `d2f7da81d0f264f50e8178990d841dba2b2f0a37f4696bedb2e5aa564042a370`, `dsh-gpui` sha256 `80f54590a62bf7b1de56a4bc7c7ec55eb0a0d49597e6c73cc76faaa569e3f08f`, built at `2026-11-29T08:51:23.639205+00:00`. The shared runtime lock was owned by other lanes at 08:54:51Z, 08:56:06Z, and 08:56:23Z (`runtime-lock.log`), so no dsh/GUI process was launched, no runtime lock was acquired by this lane, and no screenshot was taken. No stale binary was used. This does not weaken the negative findings: each failure below is a source-proven missing wire, wrong branch, discarded field, or mechanically divergent oracle behavior.

## What changed since fleet45

`revision-facts.txt` mechanically compares fleet45 `94dca89161d346718661593dcac0d0b06be36273` with exact candidate `2af33fae`:

- `apply.rs`, attachment `mod.rs`, and `Cargo.toml` are byte-identical.
- `composer_view.rs`, `file_intake.rs`, `input_bar.rs`, attachment `view.rs`, `canonical_store.rs`, `main.rs`, and `command_plane.rs` changed.
- `scoped-diff-94dca-to-2af33.txt` is the full relevant-scope diff.
- `fleet45-comparison-excerpts.txt` preserves the fleet45 behavior whose removal/changed wiring matters here.

Important changes are not uniformly positive:

1. Focused image clipboard paste existed in fleet45 (`composer_view.rs` read `ClipboardEntry::Image` and emitted `PasteImages`) but is absent at 2af33fae.
2. fleet45 gated card drop with `.when(decision.can_accept_drop)`; 2af33fae moved drop acceptance to unconditional composer-seat wrappers.
3. fleet45 extracted `details.reason` and projected localized refusal text; 2af33fae collapses upload errors to strings and sets `projection.refusal = None`.
4. The canonical store now implements much of the file-object/alias/sanitizer/rehash contract, so fleet45 AP-6 is narrowed but not fully fixed.

## Pass/partial evidence

- Plain-text paste in the focused composer still inserts text (`composer_view.rs:203-206`).
- Composer-local external path drops now reach `intake_composer_paths` in hero and docked seats (`main.rs:19503-19516,20071-20084`), and regular files/images become chip state (`main.rs:13119-13156`). This is only partial because AP-4/AP-8 are wrong.
- Upload progress events mutate progress (`main.rs:7157-7175`); remove/retry event paths exist (`main.rs:13202-13247`); progress/failure rendering is implemented in `view.rs:640-713`.
- Attachment-bearing prompt content exists (`main.rs:13267-13287,1717-1760`).
- File canonical storage now has digest object paths, filename aliases, sanitized leaf names, read-only hard-link publication, existing-object digest verification, and streaming reads (`canonical_store.rs:316-373,438-496,725-902`). This part of fleet45 AP-6 is materially improved.

## Defects

### AP-1 — Composer clipboard paste ignores every attachment payload, including images (critical; residual-worsened/regression)

Oracle: clipboard files are extracted before plain text and sent to intake (`keymap.ts:342-358`); all clipboard `File` entries and directory facts are accepted (`file-intake.ts:21-34`).

Candidate: the only paste branch reads `cx.read_from_clipboard().and_then(|item| item.text())` and inserts text (`composer_view.rs:203-206`). gpui `ClipboardItem::text()` concatenates only string entries and returns `None` for pure image entries (`gpui platform.rs:1551-1564`), even though the item exposes `entries()` (`platform.rs:1578-1585`) and macOS can return images (`mac/platform.rs:1127-1136`). The fleet45 `ClipboardEntry::Image` handling was removed (`fleet45-comparison-excerpts.txt`).

Reproduction: copy image data, a PDF, or a folder; focus the composer; press Cmd+V. Expected image/file/folder intake. Actual no attachment event/chip; at most plain text is inserted. Generic files/directories remain unrepresented by gpui, and now even images are ignored.

### AP-2 — No document-level paste routing (major; residual)

The platform-neutral router exists (`file_intake.rs:56-164`), but `usage-grep.txt` shows `ComposerFileIntake`/`PasteEvent` only in definitions, tests, exports, and migration metadata. No production GPUI document listener/adapter constructs it. Oracle document listeners route non-editable paste to the most-recent/main composer (`file-intake.ts:41-99`).

Reproduction: copy an image, focus the transcript, press Cmd+V. Expected the main/most-recent composer receives it; actual nothing reaches intake.

### AP-3 — Document-wide drop recognition, full overlay, and blocked feedback remain unwired (major; residual-narrowed/changed)

The attachment surface exposes `drag_enter`, `drag_leave`, and `drop_items` (`view.rs:230-264`) and can render a full overlay (`view.rs:768-833,1367-1384`), but `usage-grep.txt` shows no GPUI production call sites. The only production handling is two composer-seat wrappers with unconditional `.drag_over::<ExternalPaths>` tint and `.on_drop` (`main.rs:19503-19516,20071-20084`). Transcript/window drops are not recognized; surface overlay state is never driven; blocked drop feedback/dropEffect semantics are absent. Oracle document listeners cover the document and render enabled/disabled overlay (`drop-events.ts:32-94`, `ComposerAttachments.tsx:45-61`).

### AP-4 — Desktop path-reference classification is bypassed; directories silently vanish (major; residual)

The oracle-shaped classifier remains dead code (`apply.rs:565-630`; usage grep only definition/test). Production `intake_composer_paths` builds upload metadata and then loops paths: `if path.is_dir() { continue; }`; every regular non-image becomes a byte upload (`main.rs:13071-13156`). Oracle desktop behavior inserts absolute `@path` file/folder references for non-images/directories and rejects unavailable directory paths (`apply.ts:496-538`).

Reproduction: drop `/tmp/report.pdf` and `/tmp/folder`. Expected path reference chips. Actual PDF bytes upload; folder disappears silently.

### AP-5 — Refusal explanation cannot be click/tap pinned (minor; residual, now latent behind AP-9)

`view.rs:703-712` uses the shared `interactive` helper for a refused composer image; that helper only installs `.tooltip` (`view.rs:1240-1243`). gpui documents this as hover construction and hides a non-hoverable tooltip when hover ends (`gpui div.rs:538-553,2819-2844`). There is no click handler, pinned state, or dismissal lifecycle. Oracle requires `<Tooltip ... openOnClick>` because the refusal is the only explanation (`ComposerAttachments.tsx:87-109`). At 2af33fae production never populates refusal because of AP-9, so this exact path is latent, but the component remains wrong.

### AP-6 — Attachment object publication still lacks oracle-grade integrity/immutability/durability (major; residual-narrowed)

Fleet45's file-specific layout/alias/rehash/sanitizer complaints are substantially fixed: `file-objects/<shard>/<digest>`, `files/<shard>/<digest>/<name>`, aliases, read-only mode, streaming publication/read verification are now present.

Residual divergences:

- Images still publish through `publish_object` (`canonical_store.rs:630-650`), which returns success whenever metadata exists (`104-148`) without rehashing an existing object, uses write+rename rather than the staged hard-link/fsync/read-only flow, and therefore accepts a corrupted preexisting image object.
- `sync_ancestors_below_root` starts at the object parent and stops before the attachment root (`171-198`). It never performs the oracle's `ensureDurableHome` proof nor syncs the parent entry of each newly created tree level up to a durable boundary (`oracle store.ts:125-182`). Consequently a crash can still lose parent directory entries for objects whose references were already reported.
- The store is production reachable through `open_attachment_store` (`command_plane.rs:842-849`, caller `backend.rs:2467`).

### AP-7 — Pure-horizontal wheel pans over the chip rail are consumed (minor; residual)

The correct helper returns `None` for `delta_y == 0` (`u146a/mod.rs:477-502`), matching oracle `AttachmentRail.tsx:100-122`. The GPUI view bypasses it: pure horizontal input becomes `Some(delta_x)` and then `cx.stop_propagation()` (`view.rs:1284-1312`).

### AP-8 — Composer drop no longer honors `can_accept_drop`/machine-busy state (major; new regression)

`derive_input_bar` computes `machine_busy` for adjudicating/submitting/sending (`input_bar.rs:159-166`) and makes `can_accept_drop` false when locked or machine-busy (`242-246`). Main even projects `InputPhase::Sending` while `composer_submitting` (`main.rs:18811-18817`). Yet both drop wrappers unconditionally accept external paths (`main.rs:19507-19515,20075-20083`), and `intake_composer_paths` never checks that decision or phase (`13034-13156`). fleet45 installed `on_drop` only inside `.when(decision.can_accept_drop)` (`fleet45-comparison-excerpts.txt`).

Reproduction: submit a prompt, then drop a file while admission is sending. Expected blocked intake. Actual upload/chip creation starts.

### AP-9 — Upload failure reasons/host refusals are discarded and failure copy is wrong (major; new regression)

The upload error type carries `code` and `details`, including refusal `reason` (`u167a/error.rs:13-37`). `upload_composer_path` collapses failure to `error.message` (`main.rs:1485-1488`); settlement stores only an opaque string (`7177-7195`); every failure is retryable (`1386-1393`); image projection unconditionally sets `refusal = None` (`12978-12996`); `uploads_held_text` is always `file.stillUploading` (`18841-18842`). fleet45 extracted `details.reason`, made reasoned image failures nonretryable, and projected localized refusal text (`fleet45-comparison-excerpts.txt`). Oracle preserves refusal reasons (`service.ts:423-428`), uses them in chip and Enter copy (`ComposerAttachments.tsx:87-123`, `InputBar.tsx:118-141`).

Reproduction: drop an image rejected by Host admission. Expected nonretryable warning with localized reason; actual generic retryable failure. Press Enter after failure; expected failure-specific explanation, actual “still uploading”.

### AP-10 — Submitted file echo uses transient receipt id as `attachmentId` (major; new regression)

Upload receipts contain both `receiptId` and durable `file` (`u167a/types.rs:165-179`). Oracle uses the receipt id only for prompt content and uses the returned durable `file` object in pending echo attachments (`service.ts:259-275`). Candidate settlement reads only `receiptId` (`main.rs:7187-7195`); `NativeComposerAttachment` has no durable file reference field; pending echo constructs `api::FileAttachmentRef { id: attachment.receipt_id.clone().unwrap_or_default(), ... }` with local pre-upload metadata (`main.rs:13400-13419`). That value is rendered as the file attachment (`ui-chat message.rs:303-324`).

Reproduction: drop a text/PDF file, wait for ready, submit. Expected pending echo names the durable sha256 attachment reference returned by the Host. Actual echo attachmentId is the transient upload receipt UUID and does not identify the stored attachment.

## fleet45 overlap classification

| fleet45 item | fleet50 classification |
|---|---|
| AP-1 clipboard file/directory paste | residual-worsened/regressed: generic payloads still unsupported, focused image paste removed |
| AP-2 document paste routing | residual |
| AP-3 document drop overlay | residual-narrowed/changed |
| AP-4 path-reference classification | residual |
| AP-5 refusal pinning | residual latent component defect |
| AP-6 file dedup storage | residual-narrowed |
| AP-7 rail horizontal wheel | residual |
| D1 composer integration absent | changed/regressed rather than cleanly fixed |
| D4 text-only submission | fixed-with-caveats |
| D5 static indeterminate progress | fixed-with-caveats |
| new at 2af33fae | AP-8 drop gate bypass, AP-9 failure/refusal reason loss, AP-10 durable echo file reference loss |

## Evidence map

- `result.json` — machine-readable verdict and defects.
- `pass-fail-matrix.json` — pass/partial/fail matrix.
- `rust-excerpts.txt` — exact candidate excerpts with line numbers.
- `oracle-excerpts.txt` — oracle excerpts with line numbers.
- `fleet45-comparison-excerpts.txt` — fleet45 snippets proving regressions/changed wiring.
- `gpui-dependency-excerpts.txt` — exact gpui 0.2.2 clipboard and tooltip behavior.
- `usage-grep.txt` — exact candidate grep proof of dead policy/classifier/document-drop wiring.
- `revision-facts.txt` — byte comparisons and checkout facts.
- `scoped-diff-94dca-to-2af33.txt` — relevant-scope exact diff.
- `binary-verification.json`, `manifest-poll.jsonl`, `runtime-lock.log` — runtime freshness and serialization evidence.
- `commands.txt` — command trail and constraints.
