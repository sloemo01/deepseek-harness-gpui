# fleet44 validation lane: attachment-paste-drop-residual

## Verdict

**FAIL** at exact candidate `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1`.

The central26c6 candidate is much more complete than fleet40: the GPUI app now depends on and mounts the attachment rail, direct composer-card drops reach intake, image-only clipboard paste reaches intake, uploads have retry/remove/progress projection, indeterminate progress is animated, and prompt admission serializes attachment blocks before text. Those changes close or narrow several fleet40 blockers.

The lane still fails because paste/drop parity is incomplete in user-visible ways: generic clipboard files and directories cannot paste, there is no document-level paste fallback, drag/drop is only a direct composer-card drop rather than the oracle's document-wide accept/blocked overlay workflow, desktop path/drop classification is bypassed (non-image paths should become reference chips and directories must not silently vanish), Host-refusal explanations cannot be click/tap pinned, canonical file dedup storage still misses alias/integrity/durability behavior, and the now-reachable chip rail consumes pure-horizontal wheel pans that the oracle leaves native.

## Freshness and runtime facts

| fact | value |
|---|---|
| exact candidate | `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1` |
| candidate subject/date | `Fix central26 integration compile validation`, `2026-11-28 21:19:30 -0800` |
| integration central commit | `26c6a2164e6d1a6b3c4324738349bd3e89f5338b` |
| Rust parent checkout HEAD | `57a22bc1c9747bb065bf72aa8a7435697f503641` (not used as product evidence) |
| TypeScript oracle HEAD | `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` |
| manifest | `/Users/devin/dsh-fleet44-runtime/build-manifest.json` names the exact candidate |
| binary build time | `2026-11-29T05:19:43.209565+00:00` |
| binary verification | sha256/mtime match recorded in `binary-verification.log` at `2026-11-29T05:27:01Z` |
| runtime launched | no |
| launch/screenshot time | none |
| UI lock | never acquired; two attempts/rechecks found other fleet lanes owning `/tmp/dsh44-runtime-lock` (`runtime-lock.log`), and the lock was not stolen |

Runtime interaction was not needed for the verdict: each failure is a mechanically provable absence or wrong branch in exact-commit source (missing clipboard type/path, missing document listeners/callers, unused classification helper, missing alias publication, missing click-pin state). A screenshot could not contradict those source facts. No `dsh`, `dsh-gpui`, or app process was launched by this lane.

## Evidence files

- `rust-excerpts.txt` — numbered exact-candidate excerpts obtained with `git show 2675a9d...:<path>`, plus two small pinned `gpui-0.2.2` clipboard excerpts.
- `oracle-excerpts.txt` — numbered TypeScript/React oracle excerpts at oracle HEAD `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.
- `integration-grep.txt` — exact-commit integration/negative grep evidence.
- `pass-fail-matrix.json` — machine-readable surface matrix.
- `binary-verification.json` and `binary-verification.log` — runtime freshness proof.
- `runtime-lock.log` — serialization evidence.
- `commands.txt`, `revision-facts.txt`, `static-capture-timestamp.txt`.

## fleet40 overlap classification

| fleet40 item | candidate classification | evidence |
|---|---|---|
| D1 GPUI composer attachment integration absent | **fixed** | `rust/apps/dsh-gpui/Cargo.toml:20-21` includes conversation/attachment crates; `main.rs:4847-4855` handles external/paste file events; `main.rs:5066-5084` constructs `AttachmentView` and wires retry/remove; `main.rs:18590-18607` mounts the rail; `main.rs:18846,18883-18884` dynamic attachment/upload facts |
| D2 paste path discards clipboard files | **residual, narrowed** | image entries now emit `PasteImages` (`composer_view.rs:294-315`; `input_bar.rs:659-660`), but generic file/directory clipboard payloads have no representation or intake (AP-1), and document-level routing is absent (AP-2) |
| D3 no composer drop adapter | **partially fixed / residual** | direct composer card `.on_drop` now exists (`input_bar.rs:1032-1037`) and reaches `add_composer_draft_files` (`main.rs:4847-4851`), but document-wide drag tracking/overlay/blocked behavior remains unwired (AP-3) |
| D4 text-only prompt submission | **fixed** | `composer_prompt_parts` (`main.rs:1955-2045`) emits ordered File/Image parts then Text and echo attachments; `main.rs:13201-13330` admits and clears them |
| D5 static 35% indeterminate upload bar | **fixed** | `view.rs:632-653` uses `indeterminate_progress_bar` for unknown totals |
| D6 Host-refusal explanation cannot be click/tap pinned | **residual** | generic hover-only tooltip in `view.rs:684-693` and `interactive()` at `view.rs:1216-1224`; no pin state (AP-5) |
| D7 generic-file dedup storage misses alias/integrity/durability parity | **residual** | `canonical_store.rs:104-141,388-530` still publishes only digest objects, accepts preexisting object paths without digest verification, creates no per-name hard-link aliases, and lacks read-only/durable publication (AP-6) |
| fleet40 rail wheel residual risk | **newly user-reachable minor defect** | the rail is now mounted; caller contradiction at `view.rs:1266-1290` consumes pure-horizontal wheel deltas despite helper/oracle semantics (AP-7) |

## Defects

### AP-1 — Clipboard file/directory paste is still unsupported (residual, narrowed from fleet40 D2)

**Severity:** major.  
**Oracle:** `packages/client/ui-conversation/src/client/input/file-intake.ts:21-34` extracts every clipboard `File` in order and records directory membership; `keymap.ts:342-358` routes those files before text.  
**Candidate:** `rust/crates/ui-prelude/src/composer_view.rs:294-315` matches only `ClipboardEntry::Image` and `ClipboardEntry::String`; it emits `PasteImages` only for image entries. The pinned `gpui-0.2.2` dependency defines `ClipboardEntry` as only `String` or `Image` (`platform.rs:1510-1515`), and its macOS reader returns plain text before ever trying image types (`mac/platform.rs:1102-1136`). No file/directory payload path exists.

**Reproduction:** copy a ordinary file or folder in Finder and press Cmd+V in the GPUI composer. Expected oracle behavior: file/folder intake (for desktop, normally a reference chip when a host path exists); actual: no attachment chip. At best a textual path may be inserted if the pasteboard exposes one, which is not file intake. Copy an image plus text representation: the platform reader's text-first return can also hide the image payload.

### AP-2 — Paste works only when the composer editor itself is focused; no document-level composer routing exists (newly visible integration gap)

**Severity:** major.  
**Oracle:** `file-intake.ts:41-99` installs document `focusin`/`paste` routing. A file paste outside editable controls goes to the most recently focused accepting composer, otherwise the main composer; hidden/inert/modal-occluded composers are excluded.  
**Candidate:** the only composer paste implementation is the focused `ComposerInput` key handler (`composer_view.rs:294-315`). `integration-grep.txt` shows no document-level paste router in `dsh-gpui`; other clipboard reads are terminal rename/terminal paste only.

**Reproduction:** focus the transcript or another non-editable part of the conversation, copy an image, press Cmd+V. Expected: main/most-recent composer receives an image chip. Actual: nothing because the composer editor never receives the key event.

### AP-3 — Drop remains a direct-card-only path; document-wide recognition, overlay, and blocked feedback are unwired (partially fixed fleet40 D3, residual parity defect)

**Severity:** major.  
**Oracle:** `packages/client/ui-attachment/src/client/drop-events.ts:39-86` recognizes external file drags document-wide, prevents browser default, sets `dropEffect` to `copy` or `none`, tracks nested drag depth/reset, and drops files anywhere in the document when accepted. `ComposerAttachments.tsx:45-60` mounts the full `DropOverlay` whenever a file drag is active, including an empty composer and a disabled/blocked state.  
**Candidate:** `input_bar.rs:1032-1037` does add a direct `ExternalPaths` drop listener to the composer card, so the fleet40 hard blocker is narrowed. However `AttachmentView::drag_enter`, `drag_leave`, and `drop_items` (`view.rs:230-264`) have no production callers (`integration-grep.txt`), the attachment entity is omitted entirely while the draft has no attachments (`main.rs:18604-18606`), and no document/window dragenter/dragover/dragleave adapter exists. The overlay renderer at `view.rs:749-814` and deferred overlay at `view.rs:1353-1364` therefore cannot appear through the shipping composer workflow.

**Reproduction:** drag a file over the transcript/sidebar/empty composer window without releasing directly on the small composer card. Expected: full-window overlay appears immediately, with accept limits or blocked copy/cursor; dropping anywhere in the accepted document intakes the file. Actual: no overlay or state; only a release precisely over the composer card can reach the direct listener.

### AP-4 — Desktop path-reference classification is bypassed; directories silently disappear and non-image files upload as bytes (new integration defect)

**Severity:** major.  
**Oracle:** `packages/client/ui-conversation/src/client/apply.ts:498-538` classifies each picked/dropped file. On desktop, a non-image file or directory with a host path becomes a file/folder reference chip (`formatFileMention`, absolute path, folder/file appearance); images and pathless files are the upload drafts. Directory without a bridge/path and unrepresentable paths produce explicit localized rejection.  
**Candidate:** `composer_draft_files_from_paths` (`main.rs:1911-1938`) filters to `path.is_file()`, synchronously reads every regular file into memory, infers a small MIME table, and turns all of them into `DraftFile` uploads. Directories fail the `is_file` filter and vanish with no chip/error. The exact ported helper `classify_file_intake` (`u121a/apply.rs:563-630`) implements oracle branching but `integration-grep.txt` shows its only use is its own unit test; no app caller exists.

**Reproduction:** drop `/tmp/report.pdf` and `/tmp/folder` onto the composer. Expected: `report.pdf` becomes an `@/tmp/report.pdf` file reference chip and `folder/` becomes a folder reference chip. Actual: the PDF is read/uploaded as a file attachment and the folder is ignored.

### AP-5 — Host-refusal explanation still cannot be click/tap pinned (residual fleet40 D6)

**Severity:** major.  
**Oracle:** `ComposerAttachments.tsx:97-109` wraps Host-refused images in `Tooltip ... openOnClick`; the explanation remains pinned after click/tap and pointer leave, and no retry/preview is offered.  
**Candidate:** `view.rs:684-693` uses the generic `interactive(...).cursor_default()` path. `interactive` (`view.rs:1216-1224`) only attaches GPUI hover `.tooltip(...)`; there is no click/tap pinned tooltip state.

**Reproduction:** induce a Host refusal such as `IMAGE_DIMENSION_TOO_LARGE`, click the failed image chip, then move the pointer away. Expected: refusal explanation remains visible. Actual: no persistent pinned explanation.

### AP-6 — Canonical file dedup still lacks alias, integrity, and durability parity (residual fleet40 D7)

**Severity:** major.  
**Oracle:** `file-store.ts:93-140` stores canonical bytes under `file-objects` and publishes each sanitized display name as a hard-link alias under `files/<shard>/<digest>/<name>`; equal bytes share one object while retaining distinct filename paths. `store.ts:349-378` validates an existing object's digest on dedup (`ATTACHMENT_CORRUPT` on mismatch), restores read-only mode, and syncs publication directories.  
**Candidate:** `canonical_store.rs:104-141` returns success immediately when the digest path exists; `save_file`/`save_file_stream` (`canonical_store.rs:388-530`) publish only `objects/<shard>/<digest>` and return that digest path. There is no filename alias tree, no hard-link publication, no existing-object rehash during save dedup, no chmod read-only restoration, and no parent directory sync walk.

**Reproduction:** save identical bytes under two names. Expected: same `sha256:` identity plus two filename-bearing hard-link paths. Actual: same digest identity may be returned, but no distinct filename aliases exist. Corrupt an existing object and save the same bytes again: expected `ATTACHMENT_CORRUPT`; candidate accepts the existing path as valid without rehashing.

### AP-7 — Pure-horizontal wheel pans over the chip rail are consumed instead of remaining native (newly reachable minor defect)

**Severity:** minor.  
**Oracle:** `AttachmentRail.tsx:100-122` returns immediately for `deltaY === 0`; only wheel ticks with a vertical component are prevented and converted, so pure horizontal trackpad pans keep native scroll/chaining behavior.  
**Candidate:** the pure helper mirrors this (`u146a/mod.rs:477-501` returns `None` for pure horizontal), but the render caller overrides it: `view.rs:1280-1284` turns `delta_y == 0 && delta_x != 0` into `Some(delta_x)`, and `view.rs:1285-1290` always stops propagation when a step exists.

**Reproduction:** use a horizontal trackpad pan at either end of an overflowing attachment rail. Expected: native horizontal scrolling/chaining. Actual: the rail consumes the gesture even when it cannot move further.

## Passes revalidated

- Basic direct composer-card external-path drop now reaches intake (`input_bar.rs:1032-1037`, `main.rs:4847-4851`).
- Image-only clipboard paste in the focused editor now creates image draft files (`composer_view.rs:294-315`, `input_bar.rs:596-612,659-660`).
- Repeated paste/drop of identical bytes correctly creates fresh chip identities: `service.rs:39-48` and `service.rs:511-543` mint UUIDs per draft. This is not a chip-dedup defect; oracle behavior is the same (`service.ts:335-352`). Byte dedup belongs in storage and is covered by AP-6.
- Upload lifecycle publishes uploading/ready/error state, with cancellation/retry/remove wiring (`service.rs:704-913`, `main.rs:5073-5084`).
- Unknown-total upload progress is now animated rather than fixed at 35% (`view.rs:632-653`).
- Prompt admission serializes attachment content before text and registers echo attachments (`main.rs:1955-2045`, `main.rs:13201-13330`).

## Scope and cleanup

No product source was edited, no branch was switched, no commit/push/PR occurred, no cargo build/test suite/dependency install/worktree was run or created, and no binaries/node_modules/target/runtime payload state were copied into artifacts. Temporary files were confined to `/tmp` oracle excerpt staging and this artifact directory.
