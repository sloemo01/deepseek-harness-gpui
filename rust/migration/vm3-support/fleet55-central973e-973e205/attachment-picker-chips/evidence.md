# fleet55 attachment-picker-chips evidence

Lane: `attachment-picker-chips`  
Candidate: `973e20525b92dc7cd03d9f693c4dac30531dc9eb`  
TypeScript oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96`  
Prior baseline used only as historical evidence: fleet54 candidate `4e9cc5011a648ce53bcf7f3de5bf58f6454b7057`.

## Verdict

**Fail — 11 open defects.** The exact candidate did not remediate the lane. `main.rs` changed after fleet54, but all relevant attachment intake/upload/removal/submission functions and the complete `InputBarFacts` literal are byte-identical to fleet54 (`mechanical-comparison.json`). The supporting file-upload, ui-attachment, ui-conversation input/service, session-controller, upload-host, and prompt-admission files are also byte-identical. The post-fleet54 live permission/model/browser/user-question work does not enter the attachment consumer path. One central diff hunk returns a user-question composer before ordinary composer construction; oracle overlay chains also hide the fallback composer during a takeover, so this is not evidence of repair or a new attachment-picker regression in ordinary states.

## Runtime freshness and serialization

The manifest `/Users/devin/dsh-fleet55-runtime/build-manifest.json` is present, names candidate `973e20525b92dc7cd03d9f693c4dac30531dc9eb`, and reports build time `2026-11-29T12:16:25.255056+00:00`. The used binary `/Users/devin/dsh-fleet55-runtime/dsh-gpui` matched exactly:

- sha256 `4376ae89b2c97ccebe54b06a84afb971749eeeeea830e8ae0d82308b58123f2a`
- size `60422256`
- mtime `2026-11-29T12:16:25.150272Z` (`mtime_matches: true`)

The first completed runtime probe verified at `2026-11-29T12:31:48.656102Z`, acquired `/tmp/dsh55-runtime-lock` without stealing it, launched pid 38034 at `2026-11-29T12:32:09.566742Z`, captured screenshots from `12:32:30` through `12:32:53`, killed its process tree, removed `/tmp/dsh55-attachment-picker-runtime`, and released the lock at `12:32:54`. See `runtime-results-firstrun-drag-inconclusive.json`, identical final `runtime-results.json`, and reconstructed `logs/runtime-actions.jsonl` for the serialized run state.

## Runtime UI evidence

`screenshots/evidence-menu-file-absent.png` (same bytes as first-run `01-plus-slash-menu.png`) shows the plus/slash menu after clicking the plus affordance. The Add section contains Goal, Plan, and Feedback; Commands contains Compact, Permission, Export, and a skill row. **No File row exists.**

`screenshots/evidence-file-filter-empty.png` (same bytes as first-run `02-file-filtered-menu.png`) shows `/file` typed in the composer with no visible File row or file picker outcome. This directly corroborates APC-002 at the exact candidate.

The first synthetic Finder drag was inconclusive as product evidence: the Finder source window overlapped the original target coordinates, so the post-drop screenshots remained byte-identical to the initial hero and no chip inference was made. A second run was queued with the target moved left of the Finder window but never acquired the shared lock; it was killed before launching any process or driving the GUI (`runtime-second-attempt.json`). Static exact-source evidence below is independently conclusive for the chip/upload/removal behaviors.

## Mechanical freshness comparison

`static_compare.py` used only `git show <exact-commit>:path`, never the mutable parent checkout. Results in `mechanical-comparison.json`:

- `rust/apps/dsh-gpui/src/main.rs` hash changed from fleet54 (`70f3a28b…`) to candidate (`89617a1f…`), so the candidate is not stale.
- Every lane-relevant extracted block is byte-identical to fleet54: `NativeComposerAttachment`, `upload_composer_path`, `begin_text_submission`, `submit_composer_prompt`, `intake_composer_paths`, `start_composer_attachment_upload`, `remove_composer_attachment`, `retry_composer_attachment`, `sync_composer_attachment_view`, `composer_uploads_pending`, `submit_composer_admission`, and the complete `InputBarFacts` literal.
- Byte-identical support files: `u167a/client.rs`, `u167a/host.rs`, `u146a/view.rs`, `u119c/input_bar.rs`, `u119a/service.rs`, `u002/commands.rs`, `u003/session.rs`.
- `main-diff-fleet54-to-candidate.patch` is small; attachment-term hits are line-movement/context only plus the unrelated user-question early return and model-settings changes.

Exact committed-tree negative evidence (`candidate-negative-grep.txt`) in `rust/apps/dsh-gpui/src/main.rs`:

- no `ReferenceInsert`
- no `bind_file_picker`, `pick_files(`, `prompt_for_paths`, or `FilePickerFace` use
- no `fileUploads/upload`
- no `useAccess`/`remoteAccess`
- no `ConversationController` or `pump_file_uploads`
- no `attachment_error_text(` caller

## Principal defect evidence

### APC-001 — pathful files upload instead of becoming references; directories vanish (residual)

Oracle `apply.ts:498-528` splits picked/dropped desktop pathful non-images into `ReferenceInsert` mentions and only uploads browser files/pathless images. Candidate `main.rs:13047-13167` converts every path to `NativeComposerAttachment`; non-inline rows call `start_composer_attachment_upload`. At `main.rs:13133-13134`, directories are silently skipped. Exact tree grep has no `ReferenceInsert` in the GPUI consumer.

### APC-002 — File slash action/native picker absent (residual)

Oracle `apply.ts:302-311` registers a localized File action with paperclip and `inputHub.pickFiles`; `facade.ts:749-760` opens a mounted picker; `view-binding.ts:109-117` binds the native file input; `InputBar.tsx:522-529` renders it. Candidate command rows come from `commands/list`/`skills/list` (`main.rs:12035-12101`) and presentation (`main.rs:12745-12945`); plus only inserts `/` through `toggle_composer_command_menu` (`main.rs:5082-5086`). Runtime screenshots corroborate the missing row.

### APC-005 — removal does not cancel upload (residual)

Oracle `service.ts:505-529` aborts the operation controller when a draft is released. Candidate `remove_composer_attachment` (`main.rs:13215-13220`) only drops the row. `start_composer_attachment_upload` stores no task/token (`main.rs:13173-13212`), while `upload_composer_path` passes `None` for cancellation even though `u167a/client.rs:145-209` accepts a token. Late settled events are keyed only by id (`main.rs:7175-7197`).

### APC-007 — submission paint/retire/abandon lifecycle missing (residual)

Oracle `service.ts:285-319` waits a paint, abandons the echo on serialization failure, races prompt/acceptance, and settles through `onRetire`. Candidate passes `on_retire: None` (`main.rs:1670-1676`), copies only `request_id` into `ComposerPromptSubmission`, can fail `tokio::fs::read` before `session.prompt` (`main.rs:1711-1752`), and clears ready rows only after admission (`main.rs:13388-13523`).

### APC-008/APC-012 — shared/free access is not projected (residual)

Oracle `InputBar.tsx:60-66` reads `session/prompt`, `session/cancel`, and `fileUploads/upload` through `useAccess`; `ui-session/src/client/index.ts:620-638` projects remote access. Candidate hardcodes `prompt_denied: false`, `cancel_denied: false`, and computes upload denial only from session presence/noncontinuable-subagent state (`main.rs:18914-18917`). Exact grep has no access projection. The new permission preset picker is a mode/preset feature, not shared/free endpoint access.

### APC-009 — dead File presentation row data (residual/latent)

Even if a host command named `file` appears, candidate localization excludes it (`main.rs:12761-12770`) and glyph mapping excludes it (`main.rs:12872-12880`), though section ordering includes it (`main.rs:12777-12780`). Oracle expects the localized File label and paperclip (`ui-commands/tests/service.client.spec.ts:407`).

### APC-010 — refusal semantics are lost (residual)

Oracle preserves `error.details.reason` (`service.ts:423-428`) and renders a non-retryable click-to-pin refusal (`ComposerAttachments.tsx:87-109`); failed-upload hold copy uses uploadFailed/refusal (`InputBar.tsx:118-122`). Candidate collapses upload failure to a string, marks every failure `retryable: true` (`main.rs:1378-1384`), sets `projection.refusal=None` (`main.rs:13001`), and always holds submission with `file.stillUploading` (`main.rs:13397-13404`). `attachment_error_text` exists at `u119c/input_bar.rs:379-415` but has no GPUI caller.

### APC-011 — lightbox focus/trap incomplete (residual)

Oracle `ImageLightbox.tsx:40-72` initially focuses close and traps Tab. Candidate `u146a/view.rs:313-336` focuses the container's `preview_focus`; `u146a/view.rs:1391-1460` implements Escape/backdrop/close and restore but no close-button initial focus or Tab trap.

### APC-014 — external drops bypass live admission gates (residual)

Oracle `InputBar.tsx:247-277` refuses intake while uploadDenied/locked/machineBusy/addFiles gate fails. Candidate hero/docked `ExternalPaths` handlers call `intake_composer_paths` unconditionally (`main.rs:19710-19717`, `20245-20252`). That method checks session/backend/subagent/image limits but never locked, machine phase, blocked, or access denial. The derived `can_accept_drop` in `u119c/input_bar.rs:242-247` is not used by those handlers.

### APC-015 — upload concurrency queue bypassed (residual)

Oracle allows at most the configured concurrency (default 2) through `service.ts:152-174,448-459`. Rust implements an analogous queue in `u119a/service.rs:771-913`, but exact grep shows no GPUI use of `ConversationController`/`pump_file_uploads`; candidate starts each upload immediately in the per-path loop (`main.rs:13145-13166`).

## Revalidated fixed rows

- APC-003: continuable-subagent images remain inline (`main.rs:13142-13166`, `13280-13300`).
- APC-004: upload-state changes wake the composer (`main.rs:6451-6468`, `7155-7197`).
- APC-006: non-ready uploads do not silently fall back inline (`main.rs:13271-13300`, `13397-13432`), although failure copy remains wrong under APC-010.
- APC-013: non-continuable subagent intake is refused (`main.rs:13069-13083`, `u119c/input_bar.rs:339-345`).

## Artifact guide

- `defects.json` — machine-readable defect catalogue and reproductions.
- `pass-fail-matrix.json` — aspect matrix.
- `mechanical-comparison.json` — byte identity and exact candidate line locations.
- `exact-source-identity.json` — hashes of exact candidate/oracle evidence files.
- `rust-*-excerpt.txt` and `oracle-attachment-excerpts.txt` — line-numbered exact excerpts.
- `binary-verification.json`, `runtime-results*.json`, `logs/runtime-actions.jsonl` — reconstructed freshness/launch/interaction/screenshot timestamps from `runtime-results.json` because the cancelled retry truncated the original action log before ever acquiring the lock.
- `screenshots/evidence-menu-file-absent.png` and `screenshots/evidence-file-filter-empty.png` — runtime picker-absence evidence.
