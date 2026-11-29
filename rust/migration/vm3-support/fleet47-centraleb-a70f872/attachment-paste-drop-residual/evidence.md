# fleet47 lane attachment-paste-drop-residual

- Candidate under test: `a70f8725f89a66a9ba425bb05e98adaf4003fe28` (manifest validation head; manifest central label `eb495ec39`).
- Rust evidence was read only through `git show`/`git grep` at that exact commit. The mutable parent checkout was not used as product evidence and no branch/worktree was changed.
- TypeScript oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` (`4b399c39a6`, 2026-11-22).
- Artifact generation time: 2026-11-29T06:55-07:05Z (UTC); exact verification timestamps are in the JSON files.
- Verdict: **FAIL, 7 defects**. All seven fleet45 paste/drop/chip/storage defects remain residual at exact candidate `a70f8725f89a66a9ba425bb05e98adaf4003fe28`. No relevant fleet45 defect is fixed or stale; no additional composer-attachment defect was identified.

## Freshness and runtime serialization

`build-manifest.json` names candidate `a70f8725f89a66a9ba425bb05e98adaf4003fe28` and was built at `2026-11-29T06:54:46.166035+00:00`. Both binaries match the manifest exactly (`binary-verification.json`):

- `dsh`: sha256 `7424dac1b4d90a583f3e3211997a5ab28d9a507092992d3a46a4037579c0cff0`, size 61,322,320, mtime `2026-11-29T06:54:45.939715+00:00`.
- `dsh-gpui`: sha256 `4bf12c2cc894d0799ae1e714ffb08db3d1e0f704b3b8e6ef501511ad12af679d`, size 59,187,744, mtime `2026-11-29T06:54:46.046031+00:00`.

No GUI process was launched. At the runtime observation (`2026-11-29T06:57:01Z`) `/tmp/dsh47-runtime-lock` was owned by `upload-gates-retry-residual` pid 23769; it was not stolen (`runtime-lock.log`). There is no launch or screenshot timestamp. This lane's failures are exact-source-proven absences or wrong production branches: missing clipboard representation, dead document paste/drop wiring, dead classifier, missing publication steps, and a wrong wheel branch. Runtime observation cannot reverse those absences, and the fresh hashes are still recorded above.

## Mechanical revalidation since fleet45

`revision-facts.json` compares fleet45 candidate `94dca89161d346718661593dcac0d0b06be36273` with exact fleet47 candidate `a70f8725f89a66a9ba425bb05e98adaf4003fe28` by git blob id.

Byte-identical files include all decisive attachment/composer implementation files:

- `rust/crates/ui-prelude/src/composer_view.rs`
- `rust/crates/client/ui-conversation/src/units/u119c/input_bar.rs`
- `rust/crates/client/ui-conversation/src/units/u121a/apply.rs`
- `rust/crates/client/ui-conversation/src/units/u125a/file_intake.rs`
- `rust/crates/client/ui-conversation/src/units/u119a/slots.rs`
- `rust/crates/client/ui-attachment/src/units/u146a/mod.rs`
- `rust/crates/client/ui-attachment/src/units/u146a/view.rs`
- `rust/crates/attachment/attachment-local/src/units/u009b/canonical_store.rs`
- `rust/Cargo.toml` (still `gpui = "0.2.2"` at line 454)

Changed files in the relevant broad scope are only `rust/apps/dsh-gpui/src/main.rs`, `rust/apps/web/src/command_plane.rs`, and `rust/crates/boot/app-boot/src/units/u093a/factories.rs` (`relevant-name-status.txt`). `candidate-vs-fleet45-changed-files.diff` shows the factories/command-plane changes are command-runtime/model-selection/session-title composition, not paste/drop/store semantics. The `main.rs` changes are visual/session-panel/workspace-sidebar work; the only attachment-adjacent hunk removes the unrelated workspace-sidebar external-path import drop target. It adds no composer paste/drop router, classifier use, pinning, overlay wiring, or storage publication. The exact-candidate grep in `usage-grep.txt` was rerun across `rust/crates` and `rust/apps`, so the conclusions are not copied blindly from fleet45.

## Pass/partial evidence

1. **Focused-composer image paste exists.** `composer_view.rs:294-315` reads clipboard image entries and emits `PasteImages`; `input_bar.rs:596-613,659-660` converts them to `pasted-image.<ext>` `DraftFile`s; `main.rs:5024-5025` sends them to `add_composer_draft_files`; `main.rs:12278-12331` creates upload drafts/chips. This is a pass only for image clipboard payloads.
2. **A release exactly on the composer card reaches intake.** `input_bar.rs:1032-1037` registers a card-local `.on_drop`; `main.rs:5018-5022` forwards paths through `composer_draft_files_from_paths`. This is partial because classification is wrong (AP-4) and document-wide drag behavior is absent (AP-3).
3. **Progress/failure chip presentation is substantially implemented.** `view.rs:621-653` renders finite clamped or indeterminate progress; `view.rs:342-367,669-694` distinguishes retry/open/refusal. The prior static-progress defect remains fixed, subject to AP-5.
4. **Submission is not text-only.** `main.rs:12625-12675` serializes command `submittedAttachments`; `main.rs:13609-13690` builds prompt content and echo attachments for normal submission.

## Defects and reproduction

### AP-1 — Clipboard file/directory paste is unsupported (major; residual-narrowed fleet45 overlap)

Oracle: `packages/client/ui-conversation/src/client/input/file-intake.ts:21-34` accepts every clipboard `File` and uses the entry API to mark directories; `keymap.ts:342-358` sends clipboard files to intake before text.

Candidate:

- `rust/crates/ui-prelude/src/composer_view.rs:294-315` handles only `ClipboardEntry::Image` as attachments and `item.text()` as text.
- Exact dependency `gpui = 0.2.2` (`rust/Cargo.toml:452-455`) defines `ClipboardEntry` as only `String` or `Image` (`gpui-0.2.2/src/platform.rs:1502-1515`).
- Its macOS reader checks plain text and then supported image types, otherwise returns `None` (`gpui-0.2.2/src/platform/mac/platform.rs:1102-1136`).

Reproduction: copy a PDF or folder in Finder and press Cmd+V in the composer. Expected: file/folder intake chip/reference as in the oracle. Actual: no attachment chip; at most whatever plain-text representation exists is inserted.

Classification: **residual-narrowed** from fleet45/fleet44. Images pass; generic clipboard files/directories still fail.

### AP-2 — No document-level paste routing to the main/most-recent composer (major; residual)

Oracle: `file-intake.ts:41-99` installs document `focusin`/`paste` listeners, ignores editable origins, and routes files to the most recently focused accepting composer or the main composer.

Candidate: a platform-neutral policy port exists at `rust/crates/client/ui-conversation/src/units/u125a/file_intake.rs:1-5,175-190`, and slot types mention registration at `u119a/slots.rs:910-944`, but `usage-grep.txt` shows `ComposerFileIntake` only in type/definition/test/export positions and `handle_paste` only at its definition. There is no production GPUI document adapter or listener. The only real composer paste path is the focused-editor path in `composer_view.rs:294-315`.

Reproduction: copy an image, click/focus the transcript rather than the composer editor, then press Cmd+V. Expected: the main/most-recent composer receives an image chip. Actual: nothing reaches composer intake.

Classification: **residual**.

### AP-3 — Document-wide drop recognition, full overlay, and blocked feedback are unwired (major; residual)

Oracle: `packages/client/ui-attachment/src/client/drop-events.ts:32-94` installs document-level dragenter/dragover/dragleave/drop listeners and drop-effect/reset behavior; `ComposerAttachments.tsx:45-61` renders `DropOverlay` in enabled or disabled/blocked form.

Candidate:

- The behavioral surface exists (`u146a/mod.rs:184-245`) and the view exposes `drag_enter`, `drag_leave`, and `drop_items` (`view.rs:230-264`).
- The full-window overlay renderer exists (`view.rs:749-814`) and is conditionally deferred from the attachment view (`view.rs:1348-1365`).
- Exact-candidate `usage-grep.txt` shows those drag/drop methods and the standalone `ui-file-drag` overlay have no production call sites.
- `main.rs:18890-18924` mounts the attachment view only when attachments already exist, so it cannot own first-drop document feedback.
- The only composer `.on_drop` is card-local (`input_bar.rs:1032-1037`). Exact-candidate grep for `.on_drop` in the shell/conversation/attachment scope finds no other production drop target after the unrelated workspace-sidebar drop target was removed in the centraleb integration.

Reproduction: drag a file over the transcript/window without releasing exactly on the composer card. Expected immediate full-window accept or blocked overlay and document-level drop handling. Actual no overlay/state; dropping outside the card is ignored. Dragging while uploads/submission make intake unavailable also cannot show the oracle's blocked overlay.

Classification: **residual**. Card-local drop exists, so the older "no composer drop adapter at all" formulation remains partially fixed, but the oracle workflow is still absent.

### AP-4 — Desktop path-reference classification is bypassed; directories silently vanish (major; residual)

Oracle: `packages/client/ui-conversation/src/client/apply.ts:496-538` classifies each desktop file by host path. Non-image files with paths become `@/absolute/path` reference chips; directories become folder reference chips; missing directory paths and blocked phases produce localized failures. Images remain uploads.

Candidate:

- The oracle-shaped classifier exists at `rust/crates/client/ui-conversation/src/units/u121a/apply.rs:563-630`.
- `usage-grep.txt` shows that classifier occurs only at its definition and unit test; no production caller exists.
- The actual shell path conversion at `rust/apps/dsh-gpui/src/main.rs:1924-1951` filters `path.is_file()`, reads the bytes, assigns a media type, and creates `DraftFile` uploads. Directories fail `is_file` and vanish without a rejection; PDFs and other non-images are uploaded rather than inserted as path-reference chips.

Reproduction: drop `/tmp/report.pdf` and `/tmp/folder` onto the composer card. Expected: file and folder reference chips using absolute paths. Actual: the PDF is byte-uploaded as a generic file attachment and the folder silently disappears.

Classification: **residual**.

### AP-5 — Host-refusal explanation cannot be click/tap pinned (major; residual)

Oracle: `ComposerAttachments.tsx:87-109` explicitly says the refusal is the only explanation and uses `<Tooltip ... openOnClick>`.

Candidate: `view.rs:684-694` makes the refused composer frame interactive only for tooltip labeling and then sets a default cursor; the shared `interactive` helper at `view.rs:1216-1224` always uses GPUI `.tooltip(...)`. Exact gpui 0.2.2 documents that API as mouse-hover construction (`src/elements/div.rs:536-553`) and hides a non-hoverable tooltip once the element is no longer hovered (`src/elements/div.rs:2817-2828`). There is no click handler, pinned-open state, or dismissal lifecycle.

Reproduction: cause a Host image refusal, click/tap the warning image, then move the pointer away. Expected: refusal explanation remains pinned. Actual: at most transient mouse-hover tooltip behavior; clicking does not pin it.

Classification: **residual**.

### AP-6 — Canonical file dedup/layout, filename aliases, integrity validation, and durability diverge (major; residual)

This store is production-reachable: `rust/crates/boot/app-boot/src/units/u093a/factories.rs:300-317` constructs `LocalAttachmentStore::with_policy`, and `rust/apps/web/src/command_plane.rs:834-842` opens the same canonical store for the command plane.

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

Classification: **residual**. The changed factories/command-plane files did not alter the store implementation or add the missing publication steps.

### AP-7 — Pure-horizontal wheel pans over the chip rail are consumed (minor; residual)

Oracle: `AttachmentRail.tsx:100-122` says pure horizontal pans stay native; the handler returns when `deltaY === 0`.

Candidate: the platform-neutral helper implements that correctly (`u146a/mod.rs:477-501` returns `None` when `delta_y == 0`), but the GPUI view bypasses it at `view.rs:1265-1293`: pure horizontal input becomes `Some(delta_x)` and then calls `cx.stop_propagation()`.

Reproduction: use a pure horizontal trackpad pan at either end of an overflowing attachment rail. Expected: native scrolling/chaining. Actual: the rail consumes the gesture.

Classification: **residual**.

## fleet45/fleet44 overlap classification

| fleet item | fleet47 classification | reason |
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
- `gpui-dependency-excerpts.txt` — exact gpui 0.2.2 clipboard representation/macOS reader/tooltip excerpts.
- `usage-grep.txt` — exact candidate grep proof that key policy/classifier/drag methods have no production call sites.
- `revision-facts.json` — candidate/oracle commits and blob comparisons against fleet45.
- `relevant-name-status.txt` and `candidate-vs-fleet45-changed-files.diff` — relevant-scope diff; shows no paste/drop fix landed.
- `pass-fail-matrix.json` — machine-readable matrix.
- `binary-verification.json` — exact manifest, hashes, sizes, mtimes, verification timestamp.
- `runtime-lock.log` — lock observation and reason no runtime was launched.
- `commands.txt` — command trail.
