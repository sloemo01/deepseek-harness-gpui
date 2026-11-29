# fleet58 lane attachment-picker-chips — exact candidate 725e33f29b3c3e336fa9aade145c7de68d95701b

## Verdict: FAIL — all 11 fleet57 defects residual; 0 fixed; 0 new; 12/12 lane surfaces fail.

## Method
1. Verified fresh runtime binaries against /Users/devin/dsh-fleet58-runtime/build-manifest.json
   (candidate_commit matches exactly; dsh-gpui sha256 fb7cb4cc…5eeda matches; mtime 2026-11-29T14:26:27Z). See binary-verification.json.
2. Mechanical exact-candidate static comparison (no hand-waving):
   - `git diff 4265dcae..725e33f2 -- rust/` (40 files). Lane-relevant crates — ui-attachment, ui-conversation,
     file-upload, ui-core/composer, attachment, session-controller u003/session.rs — are byte-identical
     (sha256 of `git show` content per file; all IDENTICAL).
   - rust/apps/dsh-gpui/src/main.rs gained 261 insertions in 21 hunks. Every hunk is in: Browser-sidebar WebKit
     embedding (macOS), incremental streaming trajectory tail updates, sidebar guide entry, and one streaming
     unit test. No hunk overlaps the attachment intake loop (~13140–13230), upload spawn (~13232–13272),
     removal/retry (~13274–13328), command-candidate picking, or menu-row construction. Full diff preserved in
     main-rs-fleet57-to-fleet58.diff.
   - Whitespace-normalized fingerprints of all lane behavior functions are hash-identical across the two commits
     (fingerprint 41140ca211e14442 for upload/removal/retry/intake_rejection/pick_command_candidate family;
     309ae8f42fac5521 for marker windows around is_dir skip, intake_rejection, AttachmentEvent::Remove/Retry,
     commands/list, picker symbols).
   - Negative grep at exact candidate: no `prompt_for_paths`, `pick_files`, `bind_file_picker`, `ReferenceInsert`,
     or `browser_app` use in dsh-gpui main.rs. `u117b::view_binding` is imported only for
     `ComposerSubmitGesture`/`resolve_submit_mode` — the picker faces in ui-conversation remain unbound in the GPUI shell.
3. Post-fleet57 feature deltas do not touch the lane: the standalone Web permission plane and workspace pending
   approvals live in rust/apps/web and the worker plane; the permission/input-bar access-state defects (APC-008,
   APC-012) are in ui-conversation u119c/input_bar.rs and u119a/service.rs, both byte-identical. Live profile model
   turns, worker tool metadata, tool ordering, workspace-change recording, transcript streaming and WebKit browser
   work are orthogonal to picker/chip/upload-admission behavior.
4. Oracle stability: /Users/devin/repos/deepseek-harness is still at 4b399c39a6 (same head as fleet57), so oracle
   expectations are unchanged: apply.ts:498-530 addFiles (pathful files → ReferenceInsert mentions, uploads only
   for pathless/image-in-ordinary-session files), InputBar.tsx file intake wiring (installDraftFilePicker,
   registerFileIntake, retryFileUpload).

## Runtime status
Blocked — serialized runtime lock /tmp/dsh58-runtime-lock was continuously owned by other lanes during the
validation window (memory-base-light pid 44126 acquired 14:28:15Z; hero-session-list-visual pid 48650 acquired
14:29:55Z). The lock may never be stolen, so no GUI process was launched and no screenshots were taken.
Runtime evidence is not classification-decisive here: the behavior-bearing code for every lane surface is
byte-identical to the fleet57 candidate whose runtime behavior was established in fleet56/57 baselines, and the
oracle is unchanged — runtime outcomes cannot diverge. Binary was verified but never launched; no stale binary used.

## Defect classification at 725e33f2 (see defects.json)
- residual: APC-001, APC-002, APC-005, APC-007, APC-008, APC-009, APC-010, APC-011, APC-012, APC-014, APC-015 (11)
- fixed: none
- new: none
- stale: none

## Key reproduction anchors at exact candidate (main.rs @725e33f2, line numbers approximate after insertions)
- 13195–13197: `for path in paths { if path.is_dir() { continue; }` — directories vanish silently.
- 13204–13229: every non-directory path pushed as NativeComposerAttachment with `uploading: !inline`; no
  ReferenceInsert/path-mention branch exists.
- 13232–13272: start_composer_attachment_upload spawns host upload with progress callback only; no cancellation
  token stored; upload_composer_path receives no cancel owner.
- 13274–13278: remove_composer_attachment is a pure retain-by-id; in-flight upload continues invisibly.
- No File row: menu rows derive from remote commands/list + skills; even a host `file` row would execute `/file`
  as a command line rather than open a picker.
