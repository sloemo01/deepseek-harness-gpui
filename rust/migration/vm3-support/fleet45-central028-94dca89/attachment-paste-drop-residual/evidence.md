# fleet45 lane attachment-paste-drop-residual

- Candidate under test: `94dca89161d346718661593dcac0d0b06be36273` (`central_commit` in the fleet manifest: `028c2cb85`).
- Rust evidence was read only through `git show 94dca89161d346718661593dcac0d0b06be36273:<path>`; the mutable parent checkout was not used as product evidence.
- TypeScript oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`.
- Artifact generation time: 2026-11-29T06:12-06:15Z (UTC; machine-readable exact timestamps are in `binary-verification.json` and `result.json`).
- Verdict: **FAIL, 7 defects**. All seven fleet44 defects are still present at the exact candidate; none became stale because the post-fleet44 merge fixed them.

## Freshness and runtime serialization

`build-manifest.json` names candidate `94dca89161d346718661593dcac0d0b06be36273` and was built at `2026-11-29T06:01:22.763363+00:00`. Both binaries match the manifest exactly:

- `dsh`: sha256 `e3ab2e75bf9c8fe9a5e3835c134476f0238ec1ceb3d524620738c95bd363f73e`, size 59,586,688, mtime `2026-11-29T06:01:22.555485+00:00`.
- `dsh-gpui`: sha256 `5311fb821a3df62232ba7e1f7a9a9fd6367cd1ceb189e460af456ce3c76c9c8f`, size 58,362,464, mtime `2026-11-29T06:01:22.634499+00:00`.

No GUI process was launched. The runtime lock was occupied first by `memory-payload-node-attribution` and then by `memory-base-light`; it was never stolen (`runtime-lock.log`). This lane's failures are source-proven absences or wrong branches (dead production wiring, missing clipboard representation, dead classifier, missing publication steps), so runtime observation could not reverse them. There is therefore no launch or screenshot timestamp.

## What changed since fleet44

`revision-facts.txt` mechanically compares fleet44 baseline `2675a9da7b56bebc9de1c7531ad02a036ac1b2b1` with exact candidate `94dca89161d346718661593dcac0d0b06be36273`:

- Byte-identical: `composer_view.rs`, `input_bar.rs`, `apply.rs`, `keymap.rs`, `file_intake.rs`, attachment `mod.rs`/`view.rs`, and `canonical_store.rs`.
- Changed in the broad relevant scope: `rust/apps/dsh-gpui/src/main.rs` and `rust/crates/client/ui-conversation/src/units/u117a/assembler.rs`.
- The `main.rs` diff is the unrelated model-picker catalog/selection/render-seat work; it contains no paste/drop/attachment-intake hunk (`candidate-vs-fleet44-relevant-diff.txt`). The assembler implementation is transcript assembly, not paste/drop/chip intake.

Thus the fleet44 paste/drop conclusions are **residual**, not stale. This validation did not blindly copy them: the exact candidate snippets, use grep, oracle comparison, and production-store reachability were re-extracted under this artifact directory.

## Pass/partial evidence

1. **Focused-composer image paste exists.** `composer_view.rs:294-315` reads clipboard image entries and emits `PasteImages`; `input_bar.rs:596-613,659-660` converts them to `pasted-image.<ext>` `DraftFile`s; `main.rs:4866-4868` sends them to `add_composer_draft_files`; `main.rs:12002-12055` creates upload drafts/chips. This is a pass only for image clipboard payloads.
2. **A release exactly on the composer card reaches intake.** `input_bar.rs:1032-1037` registers a card-local `.on_drop`; `main.rs:4860-4864` forwards the paths. This is partial because classification is wrong (AP-4) and document-wide drag behavior is absent (AP-3).
3. **Progress/failure chip presentation is substantially implemented.** `view.rs:621-653` renders finite clamped progress or indeterminate progress; `view.rs:342-367,669-694` distinguishes retry/open/refusal. fleet40 D5 remains fixed, subject to AP-5 below.
4. **Submission is not text-only.** `main.rs:12313-12366` serializes command `submittedAttachments`; `main.rs:13357-13415` builds prompt content and echo attachments for normal submission. fleet40 D4 remains fixed.

## Defects and reproduction

### AP-1 — Clipboard file/directory paste is unsupported (major; fleet40 D2 residual-narrowed)

Oracle: `packages/client/ui-conversation/src/client/input/file-intake.ts:21-34` accepts every clipboard `File` and uses the entry API to mark directories; `keymap.ts:342-358` sends clipboard files to intake before text.

Candidate:

- `rust/crates/ui-prelude/src/composer_view.rs:294-315` handles only `ClipboardEntry::Image` as attachments and `item.text()` as text.
- Exact dependency `gpui = 0.2.2` (`rust/Cargo.toml:452-455`) defines `ClipboardEntry` as only `String` or `Image` (`gpui-0.2.2/src/platform.rs:1502-1515`).
- Its macOS reader checks plain text and then supported image types, otherwise returns `None` (`gpui-0.2.2/src/platform/mac/platform.rs:1102-1136`).

Reproduction: copy a PDF or folder in Finder and press Cmd+V in the composer. Expected: file/folder intake chip/reference as in the oracle. Actual: no attachment chip; at most whatever plain-text representation exists is inserted.

### AP-2 — No document-level paste routing to the main/most-recent composer (major; fleet44 residual)

Oracle: `file-intake.ts:41-99` installs document `focusin`/`paste` listeners, ignores editable origins, and routes files to the most recently focused accepting composer or the main composer.

Candidate: a platform-neutral policy port exists at `rust/crates/client/ui-conversation/src/units/u125a/file_intake.rs:1-5,175-190`, and slot types mention registration at `u119a/slots.rs:910-944`, but `usage-grep.txt` shows `ComposerFileIntake` only in type/definition/test/export positions and `handle_paste` only at its definition. There is no production GPUI document adapter or listener. The only real composer paste path is focused-editor `composer_view.rs:294-315`.

Reproduction: copy an image, click/focus the transcript rather than the composer editor, then press Cmd+V. Expected: the main/most-recent composer receives an image chip. Actual: nothing reaches composer intake.

### AP-3 — Document-wide drop recognition, full overlay, and blocked feedback are unwired (major; fleet40 D3 partially fixed/residual)

Oracle: `packages/client/ui-attachment/src/client/drop-events.ts:32-94` installs document-level dragenter/dragover/dragleave/drop listeners and drop-effect/reset behavior; `ComposerAttachments.tsx:45-61` renders `DropOverlay` in enabled or disabled/blocked form.

Candidate:

- The behavioral surface exists (`u146a/mod.rs:184-245`) and the view exposes `drag_enter`, `drag_leave`, and `drop_items` (`view.rs:230-264`).
- The full-window overlay renderer exists (`view.rs:749-814`) and is conditionally deferred from the attachment view (`view.rs:1348-1365`).
- `usage-grep.txt` shows those drag/drop methods and the standalone `ui-file-drag` overlay have no production call sites.
- `main.rs:18765-18767` mounts the attachment view only when attachments already exist, so it cannot own first-drop document feedback.
- The only composer `.on_drop` is card-local (`input_bar.rs:1032-1037`); the other shell `.on_drop` is workspace-file import (`main.rs:18583`).

Reproduction: drag a file over the transcript/window without releasing exactly on the composer card. Expected immediate full-window accept or blocked overlay and document-level drop handling. Actual no overlay/state; dropping outside the card is ignored. Dragging while uploads/submission make intake unavailable also cannot show the oracle's blocked overlay.

### AP-4 — Desktop path-reference classification is bypassed; directories silently vanish (major; fleet44 residual)

Oracle: `packages/client/ui-conversation/src/client/apply.ts:496-538` classifies each desktop file by host path. Non-image files with paths become `@/absolute/path` reference chips; directories become folder reference chips; missing directory paths and blocked phases produce localized failures. Images remain uploads.

Candidate:

- The oracle-shaped classifier exists at `rust/crates/client/ui-conversation/src/units/u121a/apply.rs:563-630`.
- `usage-grep.txt` shows that classifier occurs only at its definition and unit test; no production caller exists.
- The actual shell path conversion at `rust/apps/dsh-gpui/src/main.rs:1917-1944` filters `path.is_file()`, reads the bytes, assigns a media type, and creates `DraftFile` uploads. Directories fail `is_file` and vanish without a rejection; PDFs and other non-images are uploaded rather than inserted as path-reference chips.

Reproduction: drop `/tmp/report.pdf` and `/tmp/folder` onto the composer card. Expected: file and folder reference chips using absolute paths. Actual: the PDF is byte-uploaded as a generic file attachment and the folder silently disappears.

### AP-5 — Host-refusal explanation cannot be click/tap pinned (major; fleet40 D6 residual)

Oracle: `ComposerAttachments.tsx:87-109` explicitly says the refusal is the only explanation and uses `<Tooltip ... openOnClick>`.

Candidate: `view.rs:684-694` makes the refused composer frame interactive only for tooltip labeling and then sets a default cursor; the shared `interactive` helper at `view.rs:1216-1224` always uses GPUI `.tooltip(...)`. Exact gpui 0.2.2 documents that API as mouse-hover construction (`src/elements/div.rs:536-553`) and hides a non-hoverable tooltip once the element is no longer hovered (`src/elements/div.rs:2817-2828`). There is no click handler, pinned-open state, or dismissal lifecycle.

Reproduction: cause a Host image refusal, click/tap the warning image, then move the pointer away. Expected: refusal explanation remains pinned. Actual: at most transient mouse-hover tooltip behavior; clicking does not pin it.

### AP-6 — Canonical file dedup/layout, filename aliases, integrity validation, and durability diverge (major; fleet40 D7 residual)

This store is production-reachable: `rust/crates/boot/app-boot/src/units/u093a/factories.rs:300-317` constructs `LocalAttachmentStore::with_policy`, and `rust/apps/web/src/command_plane.rs:780-788` opens the same canonical store for the command plane.

Oracle:

- `file-store.ts:47-85` sanitizes a portable leaf name and derives `files/<shard>/<digest>/<name>`;
- `file-store.ts:93-107,115-140` publishes the canonical object and then a filename-bearing alias;
- `store.ts:349-378` hard-links staged objects, rehashes an existing object and raises `ATTACHMENT_CORRUPT` on mismatch, chmods the object read-only, and syncs every parent directory through the durability boundary.

Candidate (`canonical_store.rs`):

- `97-104` uses one `objects/<shard>/<digest>` path for files as well as images, not the oracle's `file-objects` plus `files/.../<name>` layout;
- `104-141` returns success immediately when any object path already exists, without rehashing it;
- `143-164` uses a weaker fallback/sanitizer (`attachment`, character-count truncation, no Windows-device/invalid-character/trailing-dot handling) than oracle `fileLeafName`;
- `388-402` and `404-502` save file bytes/stream and return refs, but never publish filename aliases, never chmod read-only, and never fsync file or parent directories;
- `504-530` returns the digest object as the host path and verifies only on read.

Reproduction: save identical bytes under two display names. Expected: one immutable canonical object plus two filename-bearing hard-link aliases. Actual: only the digest object exists. Separately corrupt an existing digest object and save the same bytes again. Expected: `ATTACHMENT_CORRUPT`; actual: the preexisting path is accepted without rehash. The missing read-only/directory-sync steps also weaken crash and tamper durability relative to the oracle.

### AP-7 — Pure-horizontal wheel pans over the chip rail are consumed (minor; fleet44 new user-reachable residual)

Oracle: `AttachmentRail.tsx:100-122` says pure horizontal pans stay native; the handler returns when `deltaY === 0`.

Candidate: the platform-neutral helper implements that correctly (`u146a/mod.rs:477-501` returns `None` when `delta_y == 0`), but the GPUI view bypasses it at `view.rs:1265-1293`: pure horizontal input becomes `Some(delta_x)` and then calls `cx.stop_propagation()`.

Reproduction: use a pure horizontal trackpad pan at either end of an overflowing attachment rail. Expected: native scrolling/chaining. Actual: the rail consumes the gesture.

## fleet44/fleet40 overlap classification

| fleet item | fleet45 classification | reason |
|---|---|---|
| D1 composer integration absent | fixed | direct image paste/card drop/draft chip path exists |
| D2 paste discards clipboard files | residual-narrowed | images fixed; generic files/directories and document routing fail (AP-1/AP-2) |
| D3 no composer drop adapter | partially fixed/residual | card-local drop exists; document overlay/workflow absent (AP-3) |
| D4 text-only submission | fixed | attachment serialization and prompt content exist |
| D5 static indeterminate progress | fixed | progress rendering implemented, with AP-5 limited to refusal pinning |
| D6 refusal pinning | residual | AP-5 |
| D7 file dedup storage | residual | AP-6 |
| fleet44 AP-7 rail horizontal wheel risk | residual | AP-7 exact bypass unchanged |

## Evidence map

- `rust-excerpts.txt` — exact candidate source excerpts with line numbers.
- `oracle-excerpts.txt` — oracle excerpts with line numbers at oracle HEAD.
- `gpui-dependency-excerpts.txt` — exact gpui 0.2.2 clipboard representation/macOS reader excerpts.
- `usage-grep.txt` — exact candidate grep proof that key policy/classifier/drag methods have no production call sites.
- `revision-facts.txt` — candidate/oracle commits and byte comparisons against fleet44.
- `candidate-vs-fleet44-relevant-diff.txt` — relevant-scope diff; shows no paste/drop fix landed.
- `pass-fail-matrix.json` — machine-readable matrix.
- `binary-verification.json` — exact manifest, hashes, sizes, mtimes, verification timestamp.
- `runtime-lock.log` — lock observations and reason no runtime was launched.
- `commands.txt` — command trail.
