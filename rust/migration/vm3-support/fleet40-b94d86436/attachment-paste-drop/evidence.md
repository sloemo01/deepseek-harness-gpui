# Validation lane: attachment-paste-drop

## Verdict

**FAIL** at central commit `b94d86436aaa20a324f00ddacd43788c1bc2ffb0`.

The Rust tree contains a substantially ported `ui-attachment` component and pure intake helpers, but the shipped GPUI composer does not wire or expose that implementation. At the exact central commit, `dsh-gpui` hard-codes zero attachments, hard-denies upload intake, does not depend on `dsh-client-ui-attachment`, reads only clipboard text on paste, has no composer drop adapter, and submits prompts as text-only. These are source-proven product defects; no hand-waved visual comparison is involved.

Runtime validation was not needed to establish this failure. `/Users/devin/dsh-fleet40-runtime/build-manifest.json` was absent when checked at `2026-11-29T03:38:16Z`, `03:41:34Z`, `03:42:28Z`, and `03:43:28Z`; polling was stopped once the static failure was conclusive. No binary was launched, no GUI lock was acquired, and no screenshots were captured. `binary_built_at` is therefore empty.

## Repository and freshness facts

| fact | value |
|---|---|
| central commit validated | `b94d86436aaa20a324f00ddacd43788c1bc2ffb0` |
| central commit object type | `commit` |
| Rust parent checkout HEAD at validation | `57a22bc1c9747bb065bf72aa8a7435697f503641` (not used as product evidence; exact central content read with `git show <central>:<path>`) |
| TypeScript oracle checkout HEAD | `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` |
| static excerpt capture | see `static-capture-timestamp.txt` |
| fresh runtime manifest | absent; see `manifest-poll.log` |
| binary build timestamp | none / not applicable |
| launch timestamp | none |
| screenshot timestamp | none |

## Evidence files

- `oracle-excerpts.txt` — numbered TypeScript/React oracle excerpts.
- `rust-excerpts.txt` — numbered Rust excerpts extracted from the exact central commit object.
- `integration-grep.txt` — mechanical negative/positive integration searches at the exact central commit.
- `dsh-gpui-Cargo.excerpt.txt` — exact dependency list; no `dsh-client-ui-attachment` dependency.
- `commands.txt` — commands used.
- `manifest-poll.log` — fresh-binary polling evidence.
- `artifact-sha256.txt` — hashes of the initial evidence files.

## Mechanical pass/fail matrix

| surface | oracle requirement and reference | Rust central evidence | result |
|---|---|---|---|
| clipboard file extraction | `clipboardFiles` preserves file order and entry-API directory membership: `packages/client/ui-conversation/src/client/input/file-intake.ts:21-34` | Pure Rust payload types exist (`rust/crates/client/ui-conversation/src/units/u121b/keymap.rs:52-66`), but the actual GPUI composer paste path reads only `item.text()` (`rust/crates/ui-prelude/src/composer_view.rs:203-206`) | **FAIL** |
| editor paste precedence | Files are offered to intake before text; file-only paste is consumed; text uses sanitized insertion: oracle `keymap.ts:123-139` | Pure `ComposerKeymap::handle_paste` mirrors this at `u121b/keymap.rs:329-356`, but it is not used by the shipping `ComposerInput` | **FAIL integrated / PASS pure helper only** |
| document paste routing | Most recently focused accepting composer, otherwise main composer; editable controls keep their own paste: `file-intake.ts:41-99` | No production use of `ComposerPastePayload` outside the pure keymap crate; see `integration-grep.txt` | **FAIL** |
| external drop recognition | Document-wide file drops are recognized; unrelated drags stay native; internal file token only counts over `[data-composer-card]`: `drop-events.ts:39-45` | Pure helpers `transfer_drag` and `Surface` exist at `ui-attachment/src/units/u146a/mod.rs:137-151,165-250`, but `AttachmentView` has no production use outside its own crate and `dsh-gpui` has no composer `.drag_over`/`.on_drop` adapter (`integration-grep.txt`) | **FAIL integrated / PASS pure helper only** |
| drop overlay | Full-viewport accept/blocked overlay with limits; document enter/leave depth and reset behavior: oracle `ComposerAttachments.tsx:56-60`, `drop-events.ts:46-80`, `DropOverlay.tsx:24-40` | Rust `AttachmentView` implements overlay state/rendering at `view.rs:227-269,723-765,1104-1118`, but no app integration means the user can never see it | **FAIL integrated** |
| path/reference vs upload classification | Desktop non-image files/directories with paths become file/folder reference chips; images and pathless files become upload drafts, in source order with oracle error precedence: `apply.ts:498-540` | `classify_file_intake` at `u121a/apply.rs:565-635` mechanically matches the oracle branching, including directory and quoting behavior | **PASS pure helper** |
| image-limit batch rejection | Whole batch rejected for continuable-child mixed input, count, per-image, and total-byte limits: `InputBar.tsx:244-275` | `intake_rejection` at `u119c/input_bar.rs:329-379` mirrors this pure branch logic | **PASS pure helper** |
| chip rail rendering/order | Images and files preserve pick order in one rail; image tiles 64px, generic file cards 240x64, hover/focus remove, progress, retry/refusal states: `ComposerAttachments.tsx:62-155` | Rust `AttachmentView` implements a closely corresponding rail at `view.rs:337-721,1002-1115`, but it is not mounted by the GPUI app | **FAIL integrated** |
| draft creation identity | Every accepted pasted/dropped file gets a fresh runtime draft id; storage, not the chip rail, is where byte dedup occurs: oracle `service.ts:335-357` | Rust `create_drafts` likewise mints a fresh UUID per file at `u119a/service.rs:511-548` | **PASS pure helper** |
| prompt admission/echo with attachments | Oracle `sendSession` serializes attachment blocks before text and registers echo attachments (`service.ts:233-318`) | `dsh-gpui` registers `attachments: Vec::new()` and prompts with only `PromptContentPart::Text` at `rust/apps/dsh-gpui/src/main.rs:963-982,1000-1016` | **FAIL** |
| composer capability facts | Oracle computes `canAcceptDrop` from live upload permission, session/subagent, lock, machine state, and `addFiles !== undefined`: `InputBar.tsx:277` | `dsh-gpui` hard-codes `attachment_count: 0`, `upload_denied: true`, and `file_intake_available: false` at `main.rs:16431,16461-16462` | **FAIL** |
| attachment crate integration | Oracle plugin supplies `conversation.input.attachments` | `rust/apps/dsh-gpui/Cargo.toml` has no `dsh-client-ui-attachment` dependency; grep finds only the crate's own manifest | **FAIL** |
| dedup storage | Equal bytes deduplicate to one digest; distinct names are hard-link aliases beside the digest; existing mismatched object is `ATTACHMENT_CORRUPT`; object mode/read-only and durable directory syncs are enforced: oracle `file-store.ts:88-133`, `store.ts:349-381`, tests `file-store.spec.ts:108-130` | Rust canonical store returns digest identity but stores/reads only `objects/<prefix>/<digest>` (`canonical_store.rs:95-145,370-520`), creates no per-name alias, accepts any preexisting object path without digest verification (`:106-108`), and does not reproduce read-only/durable publication behavior | **FAIL** |
| indeterminate upload progress | Oracle uses an animated 35% indeterminate progress bar when total is unknown (`ComposerAttachments.module.css:44-66`, `FileCard.module.css:146-176`) | Rust clamps `None` to a static 35% width at `view.rs:635-638` with no animation state | **FAIL latent component parity** |
| refused-image interaction | Oracle refusal tooltip is click/tap-pinned and remains after pointer leave; no retry/preview: `ComposerAttachments.tsx:87-123`, tests `composer-attachments.client.spec.tsx` cases around refusal pinning | Rust shows warning and a hover tooltip only; `cursor_default` at `view.rs:664-667` has no click-pin/persistent tooltip behavior | **FAIL latent component parity** |

## Defects for follow-up lanes

### D1 — GPUI composer integration is absent (release-blocking)

**Evidence:** `rust/apps/dsh-gpui/src/main.rs:16431` hard-codes `attachment_count: 0`; `:16461-16462` hard-codes `upload_denied: true` and `file_intake_available: false`; the composer slot renderer handles overlay/permission/stats but never supplies an attachment rail (`:16533-16555`). `rust/apps/dsh-gpui/Cargo.toml` lines 12-75 omit `dsh-client-ui-attachment`. `integration-grep.txt` shows `AttachmentView` references only inside its own crate.

**Reproduction:** open a session in the GPUI app, copy/paste or drop an image/file onto the composer. Expected oracle behavior: attachment chip rail or full-page drop overlay. Actual behavior compelled by source: no attachment state can exist and intake is always unavailable.

### D2 — Paste implementation discards clipboard files

**Evidence:** `rust/crates/ui-prelude/src/composer_view.rs:203-206` handles Cmd/Ctrl+V only through `cx.read_from_clipboard().and_then(|item| item.text())`. There is no file payload, MIME, or directory metadata path. Oracle `file-intake.ts:21-34` extracts file items and directory entries; `keymap.ts:123-139` routes files before text.

**Reproduction:** paste an image copied as a file/image clipboard item into the composer. Expected: image chip. Actual: nothing (unless the clipboard also carries text, in which case only text is inserted).

### D3 — No composer drop event adapter reaches attachment intake

**Evidence:** the only `.drag_over` / `.on_drop` use in `rust/apps/dsh-gpui/src/main.rs` is the workspace-file import panel at `:16152-16156`; none exists on the composer card/window. The ported `AttachmentView::drag_enter`, `drag_leave`, and `drop_items` methods (`ui-attachment/view.rs:227-269`) have no production caller (`integration-grep.txt`).

**Reproduction:** drag a file over the composer. Expected: full-page overlay, correct copy/none drop effect, chip insertion on drop. Actual: composer never receives the drop intake.

### D4 — Submission is text-only even if attachment state is later added

**Evidence:** `ChatRuntime::begin_text_submission` always registers `attachments: Vec::new()` (`main.rs:963-974`); `submit_composer_prompt` sends only `PromptContentPart::Text` (`main.rs:1000-1016`). Oracle admission sends serialized file/image blocks before text and registers attachment echo state (`service.ts:233-318`).

**Reproduction after D1-D3 are fixed without fixing this:** add an attachment chip and send. Expected: file/image prompt content plus local echo attachment. Actual: prompt remains text-only.

### D5 — Unknown-progress uploads lose the oracle's indeterminate animation

**Evidence:** oracle CSS animates a 35% bar when no deterministic width style exists (`ComposerAttachments.module.css:44-66`, `FileCard.module.css:146-176`). Rust `view.rs:635-638` renders `progress.unwrap_or(0.35)` as a fixed width; there is no indeterminate animation or reduced-motion branch.

**Reproduction:** upload/paste a file while the host has not supplied a total. Expected: moving indeterminate bar. Actual once integrated: static 35% bar.

### D6 — Refused-image explanation cannot be pinned by click/tap

**Evidence:** oracle uses `Tooltip ... openOnClick` for Host-refused image uploads and its test verifies the bubble remains after pointer leave (`ComposerAttachments.tsx:97-109`; refusal test in `composer-attachments.client.spec.tsx`). Rust uses the generic hover tooltip wrapper and then only `.cursor_default()` at `view.rs:654-667`; no click/pin state exists.

**Reproduction:** after a Host refusal such as `IMAGE_DIMENSION_TOO_LARGE`, click/tap the failed image and move the pointer away. Expected: refusal stays visible and no retry/preview. Actual once integrated: no persistent explanation on click/tap.

### D7 — Generic-file dedup storage does not meet the oracle contract

**Evidence:** oracle publishes canonical bytes and per-name hard-link aliases, deduplicating equal bytes while preserving distinct file names (`file-store.ts:88-133`); oracle dedup validates an existing object's digest and reports `ATTACHMENT_CORRUPT` on mismatch, restores read-only mode, and syncs publication directories (`store.ts:349-381`; tests `file-store.spec.ts:108-130`). Rust `canonical_store.rs` stores only `objects/<prefix>/<digest>` and returns that digest path (`:370`, `:489-491`), does not publish a name alias, immediately accepts preexisting metadata (`:106-108`) without rehashing, and has no read-only/durable directory sync equivalent.

**Reproduction:** upload identical bytes under two different names. Expected: same `sha256:` attachment id and two filename-bearing hard-link paths. Actual: same digest id may result, but no distinct filename aliases exist. Separately corrupt an existing object and save the same bytes: expected `ATTACHMENT_CORRUPT`; Rust publication can accept the path as already present.

## Non-defect observations

- The pure Rust ports for drop recognition, nested drag depth, directory-index pairing, image-limit rejection, and file/reference classification are close to the oracle and have unit-level evidence in source. They are currently unreachable from the shipping app.
- Repeated paste/drop of the same file is **not** supposed to dedup chips in the composer: both oracle and Rust create fresh draft UUIDs. Dedup is a storage/content-addressing behavior, covered above.
- The Rust rail wheel handler has a possible overscroll-propagation mismatch: `rail_wheel_step` intentionally returns `None` for pure horizontal deltas (`u146a/mod.rs:481-495`, matching the oracle's native horizontal pan rule), but the GPUI render handler manually consumes pure horizontal deltas and stops propagation (`view.rs:1056-1066`). This is recorded as a residual risk rather than counted separately because the rail is unreachable under D1.

## Scope and cleanup

No product source was edited, no commit/push/PR was made, no branch was switched, no cargo build or broad test suite was run, and no worktree or dependency installation was created. The manifest polling shell was terminated after conclusive static failure; no UI lock remains because none was acquired.
