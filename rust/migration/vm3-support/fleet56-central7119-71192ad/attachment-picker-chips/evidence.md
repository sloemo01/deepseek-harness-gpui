# fleet56 attachment-picker-chips evidence

Lane: `attachment-picker-chips`  
Candidate: `71192adb8480ad4c6102f808a241edc620829e61`  
Immediate prior baseline: fleet55 candidate `973e20525b92dc7cd03d9f693c4dac30531dc9eb` (historical evidence only)  
TypeScript oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` (clean worktree when checked)

## Verdict

**Fail — 11 open residual defects; no lane-relevant repair landed in candidate `71192adb`.** Mechanical exact-source comparison shows every lane-relevant GPUI attachment block and the complete `InputBarFacts` literal byte-identical to immediate prior candidate `973e205` (`mechanical-comparison.json`). The post-fleet55 changes visible in the relevant files are question-reply copy feedback, settings/test composition, request-context/model-catalog accounting in `u002/composer.rs`, one test setup line, and one `composer-card` debug selector; `diff-lane-term-analysis.json` finds **zero** added/removed diff lines containing attachment/upload/intake/fileUploads/ReferenceInsert/picker/lightbox/access/on_retire terms. Apart from that unrelated `u002/composer.rs` model-context change, the supporting file-upload, ui-attachment, conversation service, session-controller, upload-host, and prompt-admission files are byte-identical.

## Runtime freshness and serialization

Manifest `/Users/devin/dsh-fleet56-runtime/build-manifest.json` names candidate `71192adb8480ad4c6102f808a241edc620829e61` and build time `2026-11-29T13:05:31.842708+00:00`. The used binary `/Users/devin/dsh-fleet56-runtime/dsh-gpui` matched sha256 `965e85259f389591618204ccfee23d5094fd0c920e309c7a8c6d54995f8f1461`, size `60595824`, and mtime `2026-11-29T13:05:31.715468Z` (`binary-verification.json`). An initial probe pointing at the build-tree copy correctly refused to launch because that copy's mtime did not match the manifest; no process was launched then.

The completed corrected GUI probe verified the binary at `2026-11-29T13:30:10.414721Z`, acquired `/tmp/dsh56-runtime-lock` as lane `attachment-picker-chips`, launched pid 87428 at `2026-11-29T13:30:10.416784Z`, captured screenshots from `13:30:28` through `13:30:54`, killed its process tree, removed `/tmp/dsh56-attachment-picker-runtime`, and released the lock at `13:30:55.987331Z` (`runtime-results.json`, `logs/runtime-actions.jsonl`). Earlier attempts are preserved for audit: the first GUI pass proved the same menu absence but used a wrong Finder drag source (`runtime-results-firstrun-finder-source-miss.json`), and a retry was cancelled before lock/launch (`runtime-second-attempt.json`).

## Runtime UI evidence

- `screenshots/01-plus-slash-menu.png` (`13:30:32.066304Z`) shows the open Add/Commands menu with Goal, Plan, Feedback, Compact, Permission, Export, and a skill row; **no File row exists**.
- `screenshots/02-file-filtered-menu.png` (`13:30:33.343130Z`) shows `/file` typed with no File row or picker outcome. These two screenshots are exact-current proof for APC-002.
- `screenshots/03-after-image-drop.png` (`13:30:42.212926Z`) shows the dropped PNG as an uploading image chip with progress and a red removal affordance; the checker pixels were detected at window-relative bbox `[476,382,493,399]`.
- The probe's next click at `(644,580)` landed on that removal affordance because the partial checker bbox skewed the computed center. `screenshots/04-image-preview-lightbox.png` and `06-after-image-remove-click.png` are byte-identical to the initial hero and checker detection after removal is zero. Thus runtime proves visible chip removal, but **does not prove preview lightbox behavior**; preview conclusions remain static exact-source evidence (APC-011).
- `screenshots/07-after-pdf-drop.png` (`13:30:54.965442Z`) shows pathful `notes.pdf` as a file upload chip reading `Upload failed; click to retry`, not as an `@` file mention. This directly corroborates APC-001 and the generic retryable failure presentation aspect of APC-010.

## Mechanical freshness comparison

`static_compare.py` used only `git show <exact-commit>:path`, never the mutable parent checkout. Results in `mechanical-comparison.json`:

- `rust/apps/dsh-gpui/src/main.rs` hash changed from prior `89617a1f…` to candidate `b257e3df…`, so the candidate is fresh, not a stale fleet55 tree.
- Every lane-relevant extracted block is byte-identical to fleet55: `NativeComposerAttachment`, `upload_composer_path`, `begin_text_submission`, `submit_composer_prompt`, `intake_composer_paths`, `start_composer_attachment_upload`, `remove_composer_attachment`, `retry_composer_attachment`, `sync_composer_attachment_view`, `composer_uploads_pending`, `submit_composer_admission`, and the complete `InputBarFacts` literal.
- Byte-identical support files: `u167a/client.rs`, `u167a/host.rs`, `u146a/view.rs`, `u119a/service.rs`, `u002/commands.rs`, and `u003/session.rs`. `u002/composer.rs` changed only for request-context/model-catalog accounting; `u119c/input_bar.rs` differs only by `.debug_selector(|| "composer-card".into())` at render time, outside every attachment rule.
- `relevant-diff-plusminus.txt` lists the complete plus/minus body of the relevant-file diff: question-reply copy state/timer/test, remote-connection settings test rows, request-context/model-catalog accounting, one test blank-session setup line, and the debug selector.

Focused exact committed-tree evidence (`candidate-negative-grep.txt`, `candidate-focused-grep.txt`) in `rust/apps/dsh-gpui/src/main.rs`:

- no `ReferenceInsert`, `insert_file_references`, or `add_files(` use
- no `bind_file_picker`, `pick_files(`, `prompt_for_paths`, or `FilePickerFace` use
- no `fileUploads/upload`, `useAccess`, or `remoteAccess` projection
- no `ConversationController` or `pump_file_uploads` use
- no `attachment_error_text(` caller

The Rust conversation input facade does implement `FilePickerFace`, `bind_file_picker`, `can_pick_files`, and `pick_files` (`rust-unused-picker-face-excerpt.txt`), but the GPUI shell never references that facade or those methods.

## Principal defect evidence at exact candidate

### APC-001 — pathful files upload instead of becoming references; directories vanish (residual)

Oracle `apply.ts:498-528` splits picked/dropped desktop pathful non-images into `ReferenceInsert` mentions and only uploads browser files/pathless images. Candidate `main.rs:13052-13176` converts every path to `NativeComposerAttachment`; non-inline rows call `start_composer_attachment_upload` at `main.rs:13163-13172`. At `main.rs:13138-13140`, directories are silently skipped. Exact grep has no `ReferenceInsert` in the GPUI consumer.

### APC-002 — File slash action/native picker absent (residual)

Oracle `apply.ts:302-311` registers a localized File action with paperclip and `inputHub.pickFiles`; `facade.ts:749-760` opens a mounted picker; `view-binding.ts:109-117` binds the native file input; `InputBar.tsx:522-529` renders it. Candidate command rows come from remote `commands/list` plus `skills/list` (`main.rs:12039-12106`) and presentation (`main.rs:12750-12945`); plus only inserts `/` through `toggle_composer_command_menu` (`main.rs:13552-13570`). There is no client-side File registration, picker binding, hidden/native file input, or GPUI use of the implemented Rust picker face. Even a host-returned row named `file` would be executed as `/file` by `pick_command_candidate` (`main.rs:12227-12248`), not routed to `pickFiles`.

### APC-005 — removal does not cancel upload (residual)

Oracle `service.ts:505-529` aborts the operation controller when a draft is released. Candidate `remove_composer_attachment` (`main.rs:13220-13225`) only drops the row. `start_composer_attachment_upload` stores no task/token (`main.rs:13178-13218`), while `upload_composer_path` passes `None` for the supported cancellation parameter (`main.rs:1454-1474`); `u167a/client.rs:145-209` accepts a cancellation token. Late settled events are keyed only by id (`main.rs:7178-7198`).

### APC-007 — submission paint/retire/abandon lifecycle missing (residual)

Oracle `service.ts:285-319` waits a paint, abandons the echo on serialization failure, races prompt/acceptance, and settles through `onRetire`. Candidate passes `on_retire: None` (`main.rs:1671-1677`), copies only `request_id` into `ComposerPromptSubmission`, can fail `tokio::fs::read` before `session.prompt` (`main.rs:1712-1752`), and clears ready rows only after admission (`main.rs:13393-13528`).

### APC-008/APC-012 — shared/free access is not projected (residual)

Oracle `InputBar.tsx:60-66` reads `session/prompt`, `session/cancel`, and `fileUploads/upload` through `useAccess`; `ui-session/src/client/index.ts:620-638` projects remote access. Candidate hardcodes `prompt_denied: false` and `cancel_denied: false`, and computes upload denial only from session presence/noncontinuable-subagent state (`main.rs:18919-18922`). Exact grep has no access projection in the GPUI shell. The only access map (`main.rs:2133-2202`) is a hardcoded-true sidebar BrowserSnapshot for workspace/session row actions and does not include or feed composer prompt/cancel/upload facts.

### APC-009 — dead File presentation row data (residual/latent)

Even if a host command named `file` appears, candidate localization excludes it (`main.rs:12766-12781`) and glyph mapping excludes it (`main.rs:12877-12885`), though section ordering includes it (`main.rs:12782-12822`). Oracle expects the localized File label and paperclip (`ui-commands/tests/service.client.spec.ts:407`).

### APC-010 — refusal semantics are lost (residual)

Oracle preserves `error.details.reason` (`service.ts:423-428`) and renders a non-retryable click-to-pin refusal (`ComposerAttachments.tsx:87-109`); failed-upload hold copy uses uploadFailed/refusal (`InputBar.tsx:118-122`). Candidate collapses upload failure to a string, marks every failure `retryable: true` (`main.rs:1379-1387`), sets `projection.refusal=None` (`main.rs:13006`), and always holds submission with `file.stillUploading` (`main.rs:13402-13408`). `attachment_error_text` exists at `u119c/input_bar.rs:379-415` but has no GPUI caller.

### APC-011 — lightbox focus/trap incomplete (residual)

Oracle `ImageLightbox.tsx:40-72` initially focuses close and traps Tab. Candidate `u146a/view.rs:313-336` focuses the container's `preview_focus`; `u146a/view.rs:1391-1460` implements Escape/backdrop/close and restore but no close-button initial focus or Tab trap.

### APC-014 — external drops bypass live admission gates (residual)

Oracle `InputBar.tsx:247-277` refuses intake while uploadDenied/locked/machineBusy/addFiles gate fails. Candidate hero/docked `ExternalPaths` handlers call `intake_composer_paths` unconditionally (`main.rs:19733-19740`, `20292-20299`; see `rust-external-drop-excerpt.txt`). That method checks session/backend/subagent/image limits but never locked, machine phase, blocked, or access denial. The derived `can_accept_drop` in `u119c/input_bar.rs:242-247` is not used by those handlers.

### APC-015 — upload concurrency queue bypassed (residual)

Oracle allows at most the configured concurrency (default 2) through `service.ts:152-174,448-459`. Rust implements an analogous queue in `u119a/service.rs:771-913`, but exact grep shows no GPUI use of `ConversationController`/`pump_file_uploads`; candidate starts each upload immediately in the per-path loop (`main.rs:13150-13172`).

## Revalidated fixed rows

- APC-003: continuable-subagent images remain inline (`main.rs:13149-13172`, `13285-13305`).
- APC-004: upload-state changes wake the composer (`main.rs:6454-6474`, `7158-7198`).
- APC-006: non-ready uploads do not silently fall back inline (`main.rs:13276-13305`, `13402-13439`), although failure copy remains wrong under APC-010.
- APC-013: non-continuable subagent intake is refused (`main.rs:13074-13088`, `u119c/input_bar.rs:339-345`).

## Artifact guide

- `defects.json` — machine-readable defect catalogue and reproductions.
- `pass-fail-matrix.json` — aspect matrix.
- `mechanical-comparison.json` — byte identity and exact candidate line locations.
- `diff-lane-term-analysis.json`, `relevant-diff-plusminus.txt`, `relevant-diff-prior973e-to-candidate.patch` — proof that fleet55→fleet56 did not touch lane semantics.
- `exact-source-identity.json` — hashes of exact candidate/oracle evidence files.
- `rust-*-excerpt.txt`, `oracle-attachment-excerpts.txt`, `oracle-picker-excerpts.txt` — line-numbered exact excerpts.
- `binary-verification.json`, `runtime-results.json`, `runtime-second-attempt.json`, `logs/runtime-actions-firstrun-finder-source-miss.jsonl` — binary freshness, exact launch/screenshot times, lock ownership, and serialized runtime evidence.
- `screenshot-reconstruction-provenance.json` — transparent byte-hash provenance for materialized first-pass screenshot bytes.
- `rust-command-execution-excerpt.txt`, `rust-command-registration-plus-excerpt.txt`, `rust-command-presentation-excerpt.txt`, `rust-external-drop-excerpt.txt`, `rust-browser-access-excerpt.txt`, `rust-submission-handle-excerpt.txt`, `rust-unused-picker-face-excerpt.txt` — focused exact candidate excerpts.
