# fleet57 attachment-picker-chips evidence

Lane: `attachment-picker-chips`  
Candidate: `4265dcaee0524760e053106a80a1dab890e3831f` (`gpui-rust-rewrite` snapshot; commit subject `Expect the shipped session title projection`)  
Immediate baseline: fleet56 candidate `71192adb8480ad4c6102f808a241edc620829e61` (used only as prior evidence/change-detection baseline)  
TypeScript oracle: `/Users/devin/repos/deepseek-harness` at `4b399c39a6d1479cd84ca591b4d7c88e24d38a96` (clean worktree when checked)  
Generated: 2026-11-29T13:53:04.108652Z

## Verdict

**Fail — 11 open residual defects.** This is not a blind fleet56 copy: exact candidate files were re-read with `git show 4265dcae...:path`, hashed, block-extracted, and mechanically compared with fleet56. Every lane-relevant Rust file is byte-identical to fleet56, including `rust/apps/dsh-gpui/src/main.rs` (sha256 `b257e3dfda079b454972b232f0f27f16f9810d1aea01fafba791b5e468426b50`, 23,199 lines), the file-upload client/host, ui-attachment view, ui-conversation input bar/service/facade/hub, and the session-controller command/composer/session units (`exact-source-identity.json`). Every extracted behavior-bearing attachment block is byte-identical and starts at the same line (`mechanical-comparison.json`): `NativeComposerAttachment`, `upload_composer_path`, `begin_text_submission`, `submit_composer_prompt`, `intake_composer_paths`, `start_composer_attachment_upload`, `remove_composer_attachment`, `retry_composer_attachment`, `sync_composer_attachment_view`, `composer_uploads_pending`, `submit_composer_admission`, and the complete `InputBarFacts` literal.

The fleet56→4265dcae focused diff contains only one test expectation adding `title` in `rust/crates/api/session-controller/src/units/u002/projection_publication.rs` (`relevant-diff-fleet56-to-candidate.patch`). A full exact-commit diff scan (`diff-lane-term-analysis.json`) found no attachment/upload/intake/fileUploads/ReferenceInsert/picker/lightbox/on_retire semantic change. Its only broad term hits are unrelated approval CSS movement using a composer sizing variable and a sandbox `danger-full-access` string. None of the post-fleet56 features named in the lane brief (web failed-turn layout, timezone prompts, context disclosures, Bash schema, subagent descriptions, rooted paths, desktop remote pairing/status, file sandbox approvals, or session-title projection) touches this lane's GPUI attachment implementation.

## Runtime freshness and serialization

Manifest `/Users/devin/dsh-fleet57-runtime/build-manifest.json` names candidate `4265dcaee0524760e053106a80a1dab890e3831f` and build time `2026-11-29T13:44:49.602918+00:00`. Before any launch, `/Users/devin/dsh-fleet57-runtime/dsh-gpui` matched sha256 `7363318b4b0651c3a75243ad614fdfac1519ca85cbd73e592d3a0ef60690a1a0`, size `60,595,840`, and mtime `2026-11-29T13:44:49.500071Z`; initial verification time `2026-11-29T13:47:12.891093Z`; final dual-binary refresh `2026-11-29T13:59:34.783063Z` (`binary-verification.json`). The companion `dsh` binary also matched the manifest when checked (`09e54515931bff0ff1ce0f12511218d4191d5ef0063a95c0cbfc488d37eae6f5`, size `60,634,464`).

The runtime probe `run_runtime.py` was started after verification but never acquired `/tmp/dsh57-runtime-lock`: ownership moved continuously through other fleet57 lanes (`file-rwe-tools-residual`, `memory-payload-node-attribution`, `workspace-relaunch-autoselect-rpc`, `memory-base-light`, then `choose-workspace-picker`) between 13:45 and 13:58 UTC. This lane never stole the lock, never launched a `dsh`/`dsh-gpui` process, captured no screenshots, killed only its own waiting probe script, and removed `/tmp/dsh57-attachment-picker-runtime`; exact observations are in `runtime-results.json`. Runtime status is therefore **blocked-shared-runtime-lock-active**, not a stale-binary or missing-manifest block. Prior fleet56 screenshots/logs are **not** treated as current proof; they are baseline provenance only. The static exact-source evidence is independently conclusive because the relevant implementation is byte-identical and the oracle contract is unchanged.

## Exact-current negative evidence

`candidate-negative-grep.txt` / `mechanical-comparison.json` show in exact candidate `rust/apps/dsh-gpui/src/main.rs`:

- no `ReferenceInsert` use;
- no `bind_file_picker`, `pick_files(`, `prompt_for_paths`, or `FilePickerFace` use;
- no `fileUploads/upload`, `useAccess`, or `remoteAccess` projection;
- no `ConversationController` or `pump_file_uploads` use;
- no `attachment_error_text(` caller.

`rust-picker-face-usage.txt` and `rust-unused-picker-face-excerpt.txt` show the Rust conversation input facade does implement `FilePickerFace` (`u119b/input_facade.rs:253-256`, `1519-1548`) and a hub forwarder (`u121b/hub.rs:469-493`), but committed-tree grep has zero hits in `rust/apps/dsh-gpui`; the shell never binds or invokes it.

## Principal defects revalidated at exact candidate

### APC-001 — pathful files upload instead of becoming references; directories vanish (residual)

Oracle `packages/client/ui-conversation/src/client/apply.ts:498-528` splits desktop pathful non-images into `ReferenceInsert` mentions and only uploads browser/pathless files or images. Candidate `main.rs:13052-13176` converts every regular path into `NativeComposerAttachment`; non-inline rows immediately call `start_composer_attachment_upload` at `main.rs:13163-13172`. `main.rs:13138-13140` silently skips directories. Reproduce: drop `/tmp/notes.pdf` and a directory into an ordinary desktop composer. Expected `@` file/folder mention or visible refusal; actual PDF byte upload chip and silent directory disappearance.

### APC-002 — File slash action/native picker absent (residual)

Oracle `apply.ts:302-311` registers localized File with paperclip and invokes the input-hub picker; `input/facade.ts:749-760` opens a mounted picker; `input/editor/view-binding.ts:109-117` binds the file input; `InputBar.tsx:522-529` renders it. Candidate command rows come only from remote `commands/list` plus `skills/list` (`main.rs:12039-12106`); presentation is `main.rs:12750-12945`; plus only inserts `/` (`main.rs:13552-13570`). Even a host row named `file` would execute `/file` through `pick_command_candidate` (`main.rs:12227-12248`), not open a picker. Reproduce: open plus/command menu or filter `file`; expected File row/native picker, actual no oracle row/picker.

### APC-005 — removal does not cancel upload (residual)

Oracle `service.ts:505-529` aborts the operation controller when a draft is released. Candidate `remove_composer_attachment` (`main.rs:13220-13225`) only drops the row; `start_composer_attachment_upload` (`main.rs:13178-13218`) stores no task/token; `upload_composer_path` passes `None` for the supported cancellation parameter (`main.rs:1454-1474`) even though `u167a/client.rs:145-209` accepts cancellation. Reproduce: remove a large in-flight upload chip; expected network operation abort, actual invisible continuation.

### APC-007 — submission paint/retire/abandon lifecycle missing (residual)

Oracle `service.ts:285-319` registers `onRetire`, waits a paint, abandons failed echo serialization, and settles attachment ownership. Candidate passes `on_retire: None` (`main.rs:1671-1677`), copies only `request_id` into `ComposerPromptSubmission`, can fail `tokio::fs::read` before `session.prompt` (`main.rs:1712-1752`), and clears ready rows only after admission (`main.rs:13393-13528`). Reproduce: delete an inline image source after intake in a continuable subagent, then submit; expected abandoned/settled echo, actual potentially stranded pending echo.

### APC-008/APC-012 — shared/free access is not projected (residual)

Oracle `InputBar.tsx:60-66` reads `session/prompt`, `session/cancel`, and `fileUploads/upload` through `useAccess`; `ui-session/src/client/index.ts:620-638` projects remote access. Candidate hardcodes `prompt_denied: false` and `cancel_denied: false` and computes upload denial only from session presence/noncontinuable-subagent state (`main.rs:18919-18922`). Exact committed-tree grep has no composer access projection. Reproduce with a shared/free session missing one grant: expected exact chrome/admission denial, actual actions/intake remain incorrectly available or conversely cannot be enabled by a session-scoped grant.

### APC-009 — dead File presentation row data (residual/latent)

`file` is present in section ordering but absent from localized labels and glyph mapping (`main.rs:12766-12885`). Oracle expects localized File and paperclip (`apply.ts:304-310`, `ui-commands/tests/service.client.spec.ts:407`). Latent because APC-002 prevents the row altogether.

### APC-010 — refusal semantics are lost (residual)

Oracle preserves `error.details.reason` (`service.ts:423-428`) and renders a non-retryable click-to-pin refusal (`ComposerAttachments.tsx:87-109`); failed-upload hold copy uses uploadFailed/refusal (`InputBar.tsx:118-122`). Candidate collapses upload failure to a string (`main.rs:1478-1481`), marks every failure `retryable: true` (`main.rs:1379-1387`), sets `projection.refusal=None` (`main.rs:13006`), and always holds submission with `file.stillUploading` (`main.rs:13402-13408`). The localized `attachment_error_text` helper exists at `u119c/input_bar.rs:379-415` but has no GPUI caller.

### APC-011 — lightbox focus/trap incomplete (residual)

Oracle `ImageLightbox.tsx:40-72` initially focuses close and traps Tab. Candidate `u146a/view.rs:313-336` focuses the container's `preview_focus`; `u146a/view.rs:1391-1460` implements Escape/backdrop/close and restore but no close-button initial focus or Tab trap. Reproduce: open image preview and press Tab; expected modal trap on close control, actual container/background focus escape risk.

### APC-014 — external drops bypass live admission gates (residual)

Oracle `InputBar.tsx:247-277` refuses intake while uploadDenied/locked/machineBusy/addFiles gate fails. Candidate hero/docked `ExternalPaths` handlers call `intake_composer_paths` unconditionally (`main.rs:19733-19740`, `20292-20299`; `rust-external-drop-excerpt.txt`). That method checks session/backend/subagent/image limits but never locked, machine phase, blocked, or access denial. Derived `can_accept_drop` in `u119c/input_bar.rs:242-247` is unused. Reproduce: drop while adjudicating/submitting/sending/locked; expected refusal before intake, actual upload/chip creation.

### APC-015 — upload concurrency queue bypassed (residual)

Oracle allows at most the configured concurrency (default 2) through `service.ts:152-174,448-459`. Rust implements an analogous queue in `u119a/service.rs:771-913`, but exact grep shows no GPUI use of `ConversationController`/`pump_file_uploads`; candidate starts each upload immediately in the per-path loop (`main.rs:13150-13172`). Reproduce: drop more than two large files; expected at most two active uploads, actual all start.

## Fixed rows revalidated

- APC-003: continuable-subagent images remain inline (`main.rs:13149-13172`, `13285-13305`; unchanged).
- APC-004: upload-state changes wake the composer (`main.rs:6454-6474`, `7158-7198`; unchanged).
- APC-006: non-ready uploads do not silently fall back inline (`main.rs:13276-13305`, `13402-13439`), though failure copy remains wrong under APC-010.
- APC-013: non-continuable subagent intake is refused (`main.rs:13074-13088`, `u119c/input_bar.rs:339-345`).

## Fleet45 overlap classification

- Residual: APC-001, APC-002, APC-005, APC-007, APC-008, APC-009, APC-010, APC-011, APC-012.
- Later-wave residual: APC-014, APC-015.
- Fixed/revalidated: APC-003, APC-004, APC-006, APC-013.
- Stale: none. New in fleet57: none.

## Artifact guide

- `defects.json` — machine-readable catalogue with reproduction steps and oracle/candidate refs.
- `pass-fail-matrix.json` — aspect matrix for picker, chips, preview/removal, upload admission, and exact UI states.
- `mechanical-comparison.json`, `exact-source-identity.json` — exact hashes/line locations proving fleet56→fleet57 lane identity.
- `diff-lane-term-analysis.json`, `relevant-diff-name-status.txt`, `relevant-diff-fleet56-to-candidate.patch` — proof that post-fleet56 candidate changes do not repair this lane.
- `rust-main-attachment-excerpt.txt`, `rust-command-picker-excerpts.txt`, `rust-external-drop-excerpt.txt`, `rust-unused-picker-face-excerpt.txt`, `rust-path-classifier-excerpt.txt`, `rust-input-bar-excerpt.txt`, `rust-ui-attachment-excerpt.txt`, `rust-file-upload-client-excerpt.txt`, `rust-service-queue-excerpt.txt`, `rust-upload-admission-excerpt.txt`, `rust-upload-host-excerpt.txt` — exact candidate excerpts.
- `oracle-attachment-excerpts.txt`, `oracle-picker-access-excerpts.txt` — oracle refs with line numbers.
- `binary-verification.json`, `runtime-results.json` — binary freshness and lock-blocked runtime evidence; no screenshots exist because no process launched. Static exact-source evidence is conclusive.
- `commands.txt` — exact command record.

No product source was edited; no branch was switched; no commit, push, or PR occurred; no cargo build/test suite/dependency install ran. Temporary runtime state was removed manually after the never-launched waiter was stopped.
